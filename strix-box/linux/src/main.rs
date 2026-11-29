// strix-box v2 — Daemonless Native Linux OCI Container Engine in Pure Rust
// Zero external crates, zero background daemon, raw Linux kernel primitives:
//   - Namespaces: CLONE_NEWUTS | CLONE_NEWPID | CLONE_NEWNS | CLONE_NEWIPC (+ optional CLONE_NEWNET)
//   - Rootfs:     OverlayFS (content-addressed read-only layers + CoW upperdir) + pivot_root
//   - Limits:     cgroups v2 (memory.max, cpu.max, pids.max)
//   - Lifecycle:  run (-d detached), ps, logs, exec (nsenter), stop, rm, pull, images, rmi, build (Dockerfile), bench

use std::env;
use std::ffi::{CStr, CString};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::raw::{c_char, c_int, c_long, c_ulong, c_void};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const CLONE_NEWNS: c_int = 0x0002_0000;
const CLONE_NEWUTS: c_int = 0x0400_0000;
const CLONE_NEWIPC: c_int = 0x0800_0000;
const CLONE_NEWPID: c_int = 0x2000_0000;
const CLONE_NEWNET: c_int = 0x4000_0000;

const MS_RDONLY: c_ulong = 1;
const MS_NOSUID: c_ulong = 2;
const MS_NODEV: c_ulong = 4;
const MS_NOEXEC: c_ulong = 8;
const MS_BIND: c_ulong = 4096;
const MS_REC: c_ulong = 16384;
const MS_PRIVATE: c_ulong = 1 << 18;
const MNT_DETACH: c_int = 2;
const SIGTERM: c_int = 15;
const SIGKILL: c_int = 9;

const SYS_PIVOT_ROOT: c_long = 155; // x86_64

extern "C" {
    fn unshare(flags: c_int) -> c_int;
    fn fork() -> c_int;
    fn setsid() -> c_int;
    fn dup2(oldfd: c_int, newfd: c_int) -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn mount(
        source: *const c_char,
        target: *const c_char,
        fstype: *const c_char,
        flags: c_ulong,
        data: *const c_void,
    ) -> c_int;
    fn umount2(target: *const c_char, flags: c_int) -> c_int;
    fn chdir(path: *const c_char) -> c_int;
    fn sethostname(name: *const c_char, len: usize) -> c_int;
    fn execvp(file: *const c_char, argv: *const *const c_char) -> c_int;
    fn syscall(num: c_long, ...) -> c_long;
    fn __errno_location() -> *mut c_int;
    fn strerror(errnum: c_int) -> *const c_char;
    fn getuid() -> u32;
}

fn last_errno() -> String {
    unsafe {
        let e = *__errno_location();
        let s = CStr::from_ptr(strerror(e)).to_string_lossy().into_owned();
        format!("errno {}: {}", e, s)
    }
}

fn cstr(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|_| CString::new("").unwrap())
}

const STORE_ROOT: &str = "/var/lib/strix-box";
const CGROUP_ROOT: &str = "/sys/fs/cgroup/strix-box";

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const CYAN: &str = "\x1b[36m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const RED: &str = "\x1b[31m";

fn ensure_store() -> io::Result<()> {
    for sub in ["blobs", "images", "containers"] {
        fs::create_dir_all(Path::new(STORE_ROOT).join(sub))?;
    }
    Ok(())
}

fn pid_alive(pid: i32) -> bool {
    pid > 0 && Path::new(&format!("/proc/{}", pid)).exists()
}

// ---- Minimal JSON helpers ----
fn json_extract_str(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let bytes = after_colon.as_bytes();
    let mut i = 1;
    let mut out = String::new();
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            out.push(bytes[i + 1] as char);
            i += 2;
        } else if bytes[i] == b'"' {
            return Some(out);
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    None
}

fn json_extract_all_digests_for_layers(manifest: &str) -> Vec<String> {
    let mut digests = Vec::new();
    let Some(layers_pos) = manifest.find("\"layers\"") else {
        return digests;
    };
    let mut rest = &manifest[layers_pos..];
    while let Some(dpos) = rest.find("\"digest\"") {
        rest = &rest[dpos + 8..];
        if let Some(colon) = rest.find(':') {
            let after = rest[colon + 1..].trim_start();
            if let Some(stripped) = after.strip_prefix('"') {
                if let Some(end) = stripped.find('"') {
                    let dig = &stripped[..end];
                    if dig.starts_with("sha256:") {
                        digests.push(dig.to_string());
                    }
                    rest = &stripped[end + 1..];
                    continue;
                }
            }
        }
    }
    digests
}

fn find_amd64_manifest_digest(index_json: &str) -> Option<String> {
    let mut best: Option<String> = None;
    for chunk in index_json.split('{') {
        if chunk.contains("\"digest\"") {
            if let Some(dig) = json_extract_str(chunk, "digest") {
                best = Some(dig);
            }
        }
        if chunk.contains("\"amd64\"") && chunk.contains("\"linux\"") {
            if let Some(d) = best.clone() {
                return Some(d);
            }
        }
    }
    let mut pos = 0;
    while let Some(rel) = index_json[pos..].find("\"amd64\"") {
        let abs = pos + rel;
        let win_start = abs.saturating_sub(400);
        let win_end = (abs + 400).min(index_json.len());
        let window = &index_json[win_start..win_end];
        if window.contains("\"linux\"") && !window.contains("\"unknown\"") {
            if let Some(dig) = json_extract_str(window, "digest") {
                return Some(dig);
            }
        }
        pos = abs + 7;
    }
    None
}

fn parse_image_ref(raw: &str) -> (String, String, String) {
    let (name_part, tag) = match raw.rsplit_once(':') {
        Some((n, t)) if !t.contains('/') => (n, t),
        _ => (raw, "latest"),
    };
    let repo = if name_part.contains('/') {
        name_part.to_string()
    } else {
        format!("library/{}", name_part)
    };
    let safe = format!("{}_{}", repo.replace('/', "__"), tag);
    (repo, tag.to_string(), safe)
}

fn curl_get(url: &str, token: Option<&str>, accept: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-fsSL"]);
    if let Some(t) = token {
        cmd.args(["-H", &format!("Authorization: Bearer {}", t)]);
    }
    if let Some(a) = accept {
        cmd.args(["-H", &format!("Accept: {}", a)]);
    }
    cmd.arg(url);
    let out = cmd.output().map_err(|e| format!("curl exec failed: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "curl failed ({}): {}",
            url,
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn cmd_pull(image_ref: &str) -> Result<(), String> {
    ensure_store().map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let (repo, tag, safe) = parse_image_ref(image_ref);
    println!(
        "{}[strix-box pull]{} Pulling {}:{} (linux/amd64)...",
        CYAN, RESET, repo, tag
    );

    let auth_url = format!(
        "https://auth.docker.io/token?service=registry.docker.io&scope=repository:{}:pull",
        repo
    );
    let token_json = curl_get(&auth_url, None, None)?;
    let token = json_extract_str(&token_json, "token")
        .or_else(|| json_extract_str(&token_json, "access_token"))
        .ok_or("Failed to extract registry bearer token")?;

    let accept_all = "application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.v2+json";
    let manifest_url = format!(
        "https://registry-1.docker.io/v2/{}/manifests/{}",
        repo, tag
    );
    let mut manifest = curl_get(&manifest_url, Some(&token), Some(accept_all))?;

    if manifest.contains("\"manifests\"") && !manifest.contains("\"layers\"") {
        let amd64_digest = find_amd64_manifest_digest(&manifest)
            .ok_or("No linux/amd64 manifest found in image index")?;
        let specific_url = format!(
            "https://registry-1.docker.io/v2/{}/manifests/{}",
            repo, amd64_digest
        );
        let accept_single = "application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.v2+json";
        manifest = curl_get(&specific_url, Some(&token), Some(accept_single))?;
    }

    let layers = json_extract_all_digests_for_layers(&manifest);
    if layers.is_empty() {
        return Err("Manifest contained 0 layers".into());
    }

    let blobs_dir = Path::new(STORE_ROOT).join("blobs");
    for (i, digest) in layers.iter().enumerate() {
        let hex = digest.strip_prefix("sha256:").unwrap_or(digest);
        let layer_dir = blobs_dir.join(format!("{}.dir", hex));
        if layer_dir.exists() {
            println!(
                "  {}cached{} layer {}/{} ({})",
                GREEN,
                RESET,
                i + 1,
                layers.len(),
                &hex[..12.min(hex.len())]
            );
            continue;
        }
        let tar_path = blobs_dir.join(format!("{}.tar", hex));
        let blob_url = format!(
            "https://registry-1.docker.io/v2/{}/blobs/{}",
            repo, digest
        );
        print!(
            "  {}pull  {} layer {}/{} ({})...",
            YELLOW,
            RESET,
            i + 1,
            layers.len(),
            &hex[..12.min(hex.len())]
        );
        io::stdout().flush().ok();

        let dl = Command::new("curl")
            .args([
                "-fsSL",
                "-H",
                &format!("Authorization: Bearer {}", token),
                "-o",
                tar_path.to_str().unwrap(),
                &blob_url,
            ])
            .status()
            .map_err(|e| format!("curl blob failed: {}", e))?;
        if !dl.success() {
            return Err(format!("Failed downloading layer {}", digest));
        }

        fs::create_dir_all(&layer_dir).map_err(|e| e.to_string())?;
        let untar = Command::new("tar")
            .args([
                "-xf",
                tar_path.to_str().unwrap(),
                "-C",
                layer_dir.to_str().unwrap(),
                "--no-same-owner",
            ])
            .status()
            .map_err(|e| format!("tar failed: {}", e))?;
        let _ = fs::remove_file(&tar_path);
        if !untar.success() {
            let _ = fs::remove_dir_all(&layer_dir);
            return Err(format!("Failed extracting layer {}", digest));
        }
        println!(" {}ok{}", GREEN, RESET);
    }

    let img_dir = Path::new(STORE_ROOT).join("images").join(&safe);
    fs::create_dir_all(&img_dir).map_err(|e| e.to_string())?;
    let layers_txt = layers
        .iter()
        .map(|d| d.strip_prefix("sha256:").unwrap_or(d))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(img_dir.join("layers.txt"), &layers_txt).map_err(|e| e.to_string())?;
    fs::write(img_dir.join("ref.txt"), format!("{}:{}", repo, tag)).map_err(|e| e.to_string())?;

    println!(
        "{}Ready:{} {}:{} ({} layers) in {:.2}s",
        GREEN,
        RESET,
        repo,
        tag,
        layers.len(),
        t0.elapsed().as_secs_f64()
    );
    Ok(())
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut sum = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten() {
                if let Ok(m) = fs::symlink_metadata(e.path()) {
                    if m.is_file() {
                        sum += m.len();
                    } else if m.is_dir() && !m.file_type().is_symlink() {
                        stack.push(e.path());
                    }
                }
            }
        }
    }
    sum
}

fn cmd_images(as_json: bool) -> Result<(), String> {
    ensure_store().map_err(|e| e.to_string())?;
    let imgs_dir = Path::new(STORE_ROOT).join("images");
    let blobs_dir = Path::new(STORE_ROOT).join("blobs");
    let mut rows = Vec::new();

    if let Ok(rd) = fs::read_dir(&imgs_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let r = fs::read_to_string(p.join("ref.txt"))
                .unwrap_or_else(|_| e.file_name().to_string_lossy().into_owned())
                .trim()
                .to_string();
            let layers: Vec<String> = fs::read_to_string(p.join("layers.txt"))
                .unwrap_or_default()
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|s| s.to_string())
                .collect();
            let sz: u64 = layers
                .iter()
                .map(|hex| dir_size_bytes(&blobs_dir.join(format!("{}.dir", hex))))
                .sum();
            rows.push((r, layers.len(), sz as f64 / 1048576.0));
        }
    }

    if as_json {
        let items: Vec<String> = rows
            .iter()
            .map(|(r, l, mb)| format!("{{\"image\":\"{}\",\"layers\":{},\"mb\":{:.2}}}", r, l, mb))
            .collect();
        println!("[{}]", items.join(","));
        return Ok(());
    }

    println!(
        "{}{:<32} {:>8} {:>10}{}",
        BOLD, "IMAGE", "LAYERS", "SIZE (MB)", RESET
    );
    if rows.is_empty() {
        println!("  (no images pulled yet — run: strix-box pull alpine)");
    } else {
        for (r, l, mb) in rows {
            println!("{:<32} {:>8} {:>10.2}", r, l, mb);
        }
    }
    Ok(())
}

fn cmd_rmi(image_ref: &str) -> Result<(), String> {
    let (_, _, safe) = parse_image_ref(image_ref);
    let img_dir = Path::new(STORE_ROOT).join("images").join(&safe);
    if !img_dir.exists() {
        return Err(format!("Image '{}' not found", image_ref));
    }
    fs::remove_dir_all(&img_dir).map_err(|e| e.to_string())?;
    println!("{}Removed{} image metadata for {}", GREEN, RESET, image_ref);
    Ok(())
}

// ---- cgroups v2 ----
fn parse_mem_bytes(s: &str) -> Option<String> {
    let up = s.trim().to_uppercase();
    if let Some(v) = up.strip_suffix('G') {
        v.parse::<u64>().ok().map(|n| (n * 1024 * 1024 * 1024).to_string())
    } else if let Some(v) = up.strip_suffix('M') {
        v.parse::<u64>().ok().map(|n| (n * 1024 * 1024).to_string())
    } else if let Some(v) = up.strip_suffix('K') {
        v.parse::<u64>().ok().map(|n| (n * 1024).to_string())
    } else {
        up.parse::<u64>().ok().map(|n| n.to_string())
    }
}

fn setup_cgroup(id: &str, mem: Option<&str>, cpus: Option<f64>, pids: u32) -> Option<PathBuf> {
    let root = Path::new(CGROUP_ROOT);
    let _ = fs::create_dir_all(root);
    let _ = fs::write("/sys/fs/cgroup/cgroup.subtree_control", "+memory +cpu +pids");
    let _ = fs::write(root.join("cgroup.subtree_control"), "+memory +cpu +pids");

    let cg = root.join(id);
    if fs::create_dir_all(&cg).is_err() {
        return None;
    }
    if let Some(m) = mem.and_then(parse_mem_bytes) {
        let _ = fs::write(cg.join("memory.max"), m);
    }
    if let Some(c) = cpus {
        let period = 100_000u64;
        let quota = ((c * period as f64).round() as u64).max(1000);
        let _ = fs::write(cg.join("cpu.max"), format!("{} {}", quota, period));
    }
    let _ = fs::write(cg.join("pids.max"), pids.to_string());
    Some(cg)
}

struct RunOpts {
    image: String,
    name: Option<String>,
    mem: Option<String>,
    cpus: Option<f64>,
    pids: u32,
    net_none: bool,
    detached: bool,
    workdir: Option<String>,
    volumes: Vec<(String, String)>,
    envs: Vec<(String, String)>,
    cmd: Vec<String>,
    quiet: bool,
}

fn load_image_defaults(img_dir: &Path) -> (Vec<(String, String)>, Option<String>, Vec<String>) {
    let mut envs = Vec::new();
    if let Ok(s) = fs::read_to_string(img_dir.join("env.txt")) {
        for line in s.lines() {
            if let Some((k, v)) = line.split_once('=') {
                envs.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
    }
    let wd = fs::read_to_string(img_dir.join("workdir.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let cmd: Vec<String> = fs::read_to_string(img_dir.join("cmd.txt"))
        .ok()
        .map(|s| s.lines().filter(|l| !l.is_empty()).map(|l| l.to_string()).collect())
        .unwrap_or_default();
    (envs, wd, cmd)
}

fn run_container(opts: &RunOpts) -> Result<i32, String> {
    if unsafe { getuid() } != 0 {
        return Err("strix-box run requires root (WSL2: wsl -d Ubuntu -u root)".into());
    }
    ensure_store().map_err(|e| e.to_string())?;

    let (_, _, safe) = parse_image_ref(&opts.image);
    let img_dir = Path::new(STORE_ROOT).join("images").join(&safe);
    if !img_dir.exists() {
        if !opts.quiet {
            println!("Image '{}' not found locally; pulling...", opts.image);
        }
        cmd_pull(&opts.image)?;
    }

    let (img_envs, img_wd, img_cmd) = load_image_defaults(&img_dir);
    let mut merged_envs = img_envs;
    merged_envs.extend(opts.envs.clone());
    let final_wd = opts.workdir.clone().or(img_wd);
    let final_cmd = if !opts.cmd.is_empty() {
        opts.cmd.clone()
    } else if !img_cmd.is_empty() {
        img_cmd
    } else {
        vec!["/bin/sh".into()]
    };

    let layers_raw = fs::read_to_string(img_dir.join("layers.txt")).map_err(|e| e.to_string())?;
    let blobs_dir = Path::new(STORE_ROOT).join("blobs");
    let lower_dirs: Vec<String> = layers_raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .rev()
        .map(|hex| blobs_dir.join(format!("{}.dir", hex)).to_string_lossy().into_owned())
        .collect();
    if lower_dirs.is_empty() {
        return Err("Image has no layers".into());
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let id = opts
        .name
        .clone()
        .unwrap_or_else(|| format!("sb-{:x}", (ts & 0xffff_ffff) as u32));

    let cdir = Path::new(STORE_ROOT).join("containers").join(&id);
    let upper = cdir.join("upper");
    let work = cdir.join("work");
    let merged = cdir.join("merged");
    let _ = fs::remove_dir_all(&cdir);
    for d in [&upper, &work, &merged] {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }

    let overlay_opts = format!(
        "lowerdir={},upperdir={},workdir={}",
        lower_dirs.join(":"),
        upper.display(),
        work.display()
    );
    let c_overlay = cstr("overlay");
    let c_merged = cstr(merged.to_str().unwrap());
    let c_data = cstr(&overlay_opts);
    let mres = unsafe {
        mount(
            c_overlay.as_ptr(),
            c_merged.as_ptr(),
            c_overlay.as_ptr(),
            0,
            c_data.as_ptr() as *const c_void,
        )
    };
    if mres != 0 {
        let _ = fs::remove_dir_all(&cdir);
        return Err(format!("OverlayFS mount failed: {}", last_errno()));
    }

    if !opts.net_none {
        let etc_dir = merged.join("etc");
        let _ = fs::create_dir_all(&etc_dir);
        let _ = fs::copy("/etc/resolv.conf", etc_dir.join("resolv.conf"));
    }

    let cg_path = setup_cgroup(&id, opts.mem.as_deref(), opts.cpus, opts.pids);

    let sup_pid = unsafe { fork() };
    if sup_pid < 0 {
        let _ = unsafe { umount2(c_merged.as_ptr(), MNT_DETACH) };
        let _ = fs::remove_dir_all(&cdir);
        return Err(format!("fork supervisor failed: {}", last_errno()));
    }

    if sup_pid == 0 {
        if opts.detached {
            unsafe {
                setsid();
            }
            if let Ok(logf) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(cdir.join("output.log"))
            {
                let fd = logf.as_raw_fd();
                unsafe {
                    dup2(fd, 1);
                    dup2(fd, 2);
                }
            }
            if let Ok(nullf) = OpenOptions::new().read(true).open("/dev/null") {
                unsafe {
                    dup2(nullf.as_raw_fd(), 0);
                }
            }
        }

        let mut flags = CLONE_NEWUTS | CLONE_NEWPID | CLONE_NEWNS | CLONE_NEWIPC;
        if opts.net_none {
            flags |= CLONE_NEWNET;
        }
        if unsafe { unshare(flags) } != 0 {
            eprintln!("strix-box: unshare failed: {}", last_errno());
            std::process::exit(126);
        }

        let pid1 = unsafe { fork() };
        if pid1 < 0 {
            eprintln!("strix-box: fork PID 1 failed: {}", last_errno());
            std::process::exit(126);
        }

        if pid1 == 0 {
            let c_slash = cstr("/");
            unsafe {
                mount(
                    std::ptr::null(),
                    c_slash.as_ptr(),
                    std::ptr::null(),
                    MS_REC | MS_PRIVATE,
                    std::ptr::null(),
                );
            }

            for (host_src, cont_dst) in &opts.volumes {
                let target = merged.join(cont_dst.trim_start_matches('/'));
                let _ = fs::create_dir_all(&target);
                let c_src = cstr(host_src);
                let c_dst = cstr(target.to_str().unwrap());
                unsafe {
                    mount(
                        c_src.as_ptr(),
                        c_dst.as_ptr(),
                        std::ptr::null(),
                        MS_BIND | MS_REC,
                        std::ptr::null(),
                    );
                }
            }

            let dev_dir = merged.join("dev");
            let _ = fs::create_dir_all(&dev_dir);
            for node in ["null", "zero", "random", "urandom", "tty"] {
                let src = format!("/dev/{}", node);
                let dst = dev_dir.join(node);
                if Path::new(&src).exists() {
                    let _ = OpenOptions::new().create(true).write(true).open(&dst);
                    let c_src = cstr(&src);
                    let c_dst = cstr(dst.to_str().unwrap());
                    unsafe {
                        mount(
                            c_src.as_ptr(),
                            c_dst.as_ptr(),
                            std::ptr::null(),
                            MS_BIND,
                            std::ptr::null(),
                        );
                    }
                }
            }

            let old_root = merged.join(".old_root");
            let _ = fs::create_dir_all(&old_root);
            unsafe {
                mount(
                    c_merged.as_ptr(),
                    c_merged.as_ptr(),
                    std::ptr::null(),
                    MS_BIND | MS_REC,
                    std::ptr::null(),
                );
            }
            let c_old = cstr(old_root.to_str().unwrap());
            let pr = unsafe { syscall(SYS_PIVOT_ROOT, c_merged.as_ptr(), c_old.as_ptr()) };
            if pr != 0 {
                eprintln!("strix-box: pivot_root failed: {}", last_errno());
                std::process::exit(126);
            }
            unsafe {
                chdir(c_slash.as_ptr());
            }

            let _ = fs::create_dir_all("/proc");
            let c_proc = cstr("proc");
            let c_proc_dir = cstr("/proc");
            unsafe {
                mount(
                    c_proc.as_ptr(),
                    c_proc_dir.as_ptr(),
                    c_proc.as_ptr(),
                    MS_NOSUID | MS_NOEXEC | MS_NODEV,
                    std::ptr::null(),
                );
            }

            let _ = fs::create_dir_all("/sys");
            let c_sys = cstr("sysfs");
            let c_sys_dir = cstr("/sys");
            unsafe {
                mount(
                    c_sys.as_ptr(),
                    c_sys_dir.as_ptr(),
                    c_sys.as_ptr(),
                    MS_RDONLY | MS_NOSUID | MS_NOEXEC | MS_NODEV,
                    std::ptr::null(),
                );
            }

            let c_old_rel = cstr("/.old_root");
            unsafe {
                umount2(c_old_rel.as_ptr(), MNT_DETACH);
            }
            let _ = fs::remove_dir("/.old_root");

            let c_host = cstr(&id);
            unsafe {
                sethostname(c_host.as_ptr(), id.len());
            }

            for (k, _) in env::vars() {
                env::remove_var(k);
            }
            env::set_var(
                "PATH",
                "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
            );
            env::set_var("TERM", "xterm-256color");
            env::set_var("HOME", "/root");
            env::set_var("HOSTNAME", &id);
            for (k, v) in &merged_envs {
                env::set_var(k, v);
            }
            if let Some(wd) = &final_wd {
                let _ = fs::create_dir_all(wd);
                let c_wd = cstr(wd);
                unsafe {
                    chdir(c_wd.as_ptr());
                }
            }

            let argv_strs: Vec<CString> = final_cmd.iter().map(|s| cstr(s)).collect();
            let mut argv_ptrs: Vec<*const c_char> = argv_strs.iter().map(|s| s.as_ptr()).collect();
            argv_ptrs.push(std::ptr::null());

            unsafe {
                execvp(argv_ptrs[0], argv_ptrs.as_ptr());
            }
            eprintln!("strix-box: exec failed: {}", last_errno());
            std::process::exit(127);
        } else {
            if let Some(cg) = &cg_path {
                let _ = fs::write(cg.join("cgroup.procs"), pid1.to_string());
            }
            let _ = fs::write(
                cdir.join("state.txt"),
                format!("id={}\nimage={}\npid={}\nstatus=running\n", id, opts.image, pid1),
            );
            let mut st: c_int = 0;
            unsafe {
                waitpid(pid1, &mut st, 0);
            }
            let code = if (st & 0x7f) == 0 {
                (st >> 8) & 0xff
            } else {
                128 + (st & 0x7f)
            };
            let _ = fs::write(
                cdir.join("state.txt"),
                format!("id={}\nimage={}\npid=0\nstatus=exited({})\n", id, opts.image, code),
            );
            std::process::exit(code);
        }
    }

    if opts.detached {
        println!("{}", id);
        return Ok(0);
    }

    let mut sup_st: c_int = 0;
    unsafe {
        waitpid(sup_pid, &mut sup_st, 0);
    }
    let exit_code = if (sup_st & 0x7f) == 0 {
        (sup_st >> 8) & 0xff
    } else {
        128 + (sup_st & 0x7f)
    };

    unsafe {
        umount2(c_merged.as_ptr(), MNT_DETACH);
    }
    if let Some(cg) = cg_path {
        let _ = fs::remove_dir(&cg);
    }
    let _ = fs::remove_dir_all(&cdir);
    Ok(exit_code)
}

// ---- Detached lifecycle commands: ps, logs, exec, stop, rm ----
fn read_state(cdir: &Path) -> (String, String, i32, String) {
    let st = fs::read_to_string(cdir.join("state.txt")).unwrap_or_default();
    let (mut id, mut img, mut pid, mut status) = (String::new(), String::new(), 0i32, String::new());
    for line in st.lines() {
        if let Some(v) = line.strip_prefix("id=") { id = v.into(); }
        if let Some(v) = line.strip_prefix("image=") { img = v.into(); }
        if let Some(v) = line.strip_prefix("pid=") { pid = v.parse().unwrap_or(0); }
        if let Some(v) = line.strip_prefix("status=") { status = v.into(); }
    }
    if status == "running" && pid > 0 && !pid_alive(pid) {
        status = "stopped".into();
    }
    (id, img, pid, status)
}

fn cmd_ps(as_json: bool) -> Result<(), String> {
    ensure_store().map_err(|e| e.to_string())?;
    let croot = Path::new(STORE_ROOT).join("containers");
    let mut rows = Vec::new();
    if let Ok(rd) = fs::read_dir(&croot) {
        for e in rd.flatten() {
            let (id, img, pid, status) = read_state(&e.path());
            if !id.is_empty() {
                rows.push((id, img, pid, status));
            }
        }
    }
    if as_json {
        let items: Vec<String> = rows
            .iter()
            .map(|(id, img, pid, st)| {
                format!(
                    "{{\"id\":\"{}\",\"image\":\"{}\",\"pid\":{},\"status\":\"{}\"}}",
                    id, img, pid, st
                )
            })
            .collect();
        println!("[{}]", items.join(","));
        return Ok(());
    }
    println!(
        "{}{:<20} {:<24} {:>7}  {:<12}{}",
        BOLD, "CONTAINER", "IMAGE", "PID", "STATUS", RESET
    );
    if rows.is_empty() {
        println!("  (no active containers)");
    } else {
        for (id, img, pid, st) in rows {
            println!("{:<20} {:<24} {:>7}  {:<12}", id, img, pid, st);
        }
    }
    Ok(())
}

fn cmd_logs(id: &str) -> Result<(), String> {
    let logp = Path::new(STORE_ROOT).join("containers").join(id).join("output.log");
    if !logp.exists() {
        return Err(format!("No logs found for container '{}'", id));
    }
    let content = fs::read_to_string(&logp).map_err(|e| e.to_string())?;
    print!("{}", content);
    Ok(())
}

fn cmd_exec(id: &str, cmd: &[String]) -> Result<i32, String> {
    if cmd.is_empty() {
        return Err("Usage: strix-box exec <container> <cmd...>".into());
    }
    let cdir = Path::new(STORE_ROOT).join("containers").join(id);
    if !cdir.exists() {
        return Err(format!("Container '{}' not found", id));
    }
    let (_, _, pid, _) = read_state(&cdir);
    if !pid_alive(pid) {
        return Err(format!("Container '{}' is not running", id));
    }
    let status = Command::new("nsenter")
        .args(["-t", &pid.to_string(), "-a", "--"])
        .args(cmd)
        .status()
        .map_err(|e| format!("nsenter failed: {}", e))?;
    Ok(status.code().unwrap_or(1))
}

fn cmd_stop(id: &str, remove: bool) -> Result<(), String> {
    let cdir = Path::new(STORE_ROOT).join("containers").join(id);
    if !cdir.exists() {
        return Err(format!("Container '{}' not found", id));
    }
    let (_, _, pid, _) = read_state(&cdir);
    if pid_alive(pid) {
        unsafe {
            kill(pid, SIGTERM);
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        if pid_alive(pid) {
            unsafe {
                kill(pid, SIGKILL);
            }
        }
    }
    let merged = cdir.join("merged");
    let c_merged = cstr(merged.to_str().unwrap());
    unsafe {
        umount2(c_merged.as_ptr(), MNT_DETACH);
    }
    let _ = fs::remove_dir(Path::new(CGROUP_ROOT).join(id));
    if remove {
        let _ = fs::remove_dir_all(&cdir);
        println!("{}Removed{} container {}", GREEN, RESET, id);
    } else {
        println!("{}Stopped{} container {}", GREEN, RESET, id);
    }
    Ok(())
}

// ---- Native Dockerfile Builder (strix-box build -t <name> [context_dir]) ----
fn copy_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    if src.is_file() {
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p)?;
        }
        fs::copy(src, dst)?;
    } else if src.is_dir() {
        fs::create_dir_all(dst)?;
        for e in fs::read_dir(src)? {
            let e = e?;
            copy_recursive(&e.path(), &dst.join(e.file_name()))?;
        }
    }
    Ok(())
}

fn cmd_build(tag_name: &str, context_dir: &str) -> Result<(), String> {
    if unsafe { getuid() } != 0 {
        return Err("strix-box build requires root".into());
    }
    ensure_store().map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let ctx = Path::new(context_dir);
    let df_path = ctx.join("Dockerfile");
    let df = fs::read_to_string(&df_path)
        .map_err(|e| format!("Cannot read {}: {}", df_path.display(), e))?;

    let mut base_layers: Vec<String> = Vec::new();
    let mut envs: Vec<(String, String)> = Vec::new();
    let mut workdir: Option<String> = None;
    let mut default_cmd: Vec<String> = Vec::new();

    let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let build_layer_id = format!("build-{:x}", (ts & 0xffff_ffff_ffff) as u64);
    let blobs_dir = Path::new(STORE_ROOT).join("blobs");
    let upper_layer = blobs_dir.join(format!("{}.dir", build_layer_id));
    let work_dir = Path::new(STORE_ROOT).join("containers").join(format!("_work-{}", build_layer_id));
    let merged_dir = Path::new(STORE_ROOT).join("containers").join(format!("_merged-{}", build_layer_id));
    fs::create_dir_all(&upper_layer).map_err(|e| e.to_string())?;

    println!(
        "{}[strix-box build]{} Building '{}' from {}...",
        CYAN, RESET, tag_name, df_path.display()
    );

    for (lineno, raw_line) in df.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (instr, rest) = match line.split_once(char::is_whitespace) {
            Some((a, b)) => (a.to_ascii_uppercase(), b.trim()),
            None => continue,
        };

        match instr.as_str() {
            "FROM" => {
                println!("  {}STEP{} FROM {}", YELLOW, RESET, rest);
                let (_, _, safe) = parse_image_ref(rest);
                let base_dir = Path::new(STORE_ROOT).join("images").join(&safe);
                if !base_dir.exists() {
                    cmd_pull(rest)?;
                }
                let raw = fs::read_to_string(base_dir.join("layers.txt")).map_err(|e| e.to_string())?;
                base_layers = raw
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|s| s.to_string())
                    .collect();
                let (be, bw, bc) = load_image_defaults(&base_dir);
                envs = be;
                workdir = bw;
                default_cmd = bc;
            }
            "WORKDIR" => {
                println!("  {}STEP{} WORKDIR {}", YELLOW, RESET, rest);
                workdir = Some(rest.to_string());
                let _ = fs::create_dir_all(upper_layer.join(rest.trim_start_matches('/')));
            }
            "ENV" => {
                println!("  {}STEP{} ENV {}", YELLOW, RESET, rest);
                if let Some((k, v)) = rest.split_once('=').or_else(|| rest.split_once(char::is_whitespace)) {
                    envs.push((k.trim().to_string(), v.trim().trim_matches('"').to_string()));
                }
            }
            "COPY" | "ADD" => {
                println!("  {}STEP{} COPY {}", YELLOW, RESET, rest);
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() < 2 {
                    return Err(format!("Line {}: COPY requires <src> <dst>", lineno + 1));
                }
                let src = ctx.join(parts[0]);
                let raw_dst = parts[1];
                let resolved_dst = if raw_dst.starts_with('/') {
                    raw_dst.to_string()
                } else {
                    format!("{}/{}", workdir.as_deref().unwrap_or(""), raw_dst)
                };
                let dst = if raw_dst.ends_with('/') || raw_dst == "." {
                    let base = upper_layer.join(resolved_dst.trim_start_matches('/'));
                    if src.is_file() {
                        base.join(src.file_name().unwrap())
                    } else {
                        base
                    }
                } else {
                    upper_layer.join(resolved_dst.trim_start_matches('/'))
                };
                copy_recursive(&src, &dst)
                    .map_err(|e| format!("COPY {} -> {} failed: {}", src.display(), dst.display(), e))?;
            }
            "RUN" => {
                println!("  {}STEP{} RUN {}", YELLOW, RESET, rest);
                if base_layers.is_empty() {
                    return Err("RUN before FROM".into());
                }
                let _ = fs::remove_dir_all(&work_dir);
                let _ = fs::remove_dir_all(&merged_dir);
                fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;
                fs::create_dir_all(&merged_dir).map_err(|e| e.to_string())?;

                let lowers: Vec<String> = base_layers
                    .iter()
                    .rev()
                    .map(|h| blobs_dir.join(format!("{}.dir", h)).to_string_lossy().into_owned())
                    .collect();
                let ov_opts = format!(
                    "lowerdir={},upperdir={},workdir={}",
                    lowers.join(":"),
                    upper_layer.display(),
                    work_dir.display()
                );
                let c_ov = cstr("overlay");
                let c_m = cstr(merged_dir.to_str().unwrap());
                let c_d = cstr(&ov_opts);
                if unsafe { mount(c_ov.as_ptr(), c_m.as_ptr(), c_ov.as_ptr(), 0, c_d.as_ptr() as *const c_void) } != 0 {
                    return Err(format!("Build OverlayFS mount failed: {}", last_errno()));
                }
                let _ = fs::create_dir_all(merged_dir.join("etc"));
                let _ = fs::copy("/etc/resolv.conf", merged_dir.join("etc/resolv.conf"));

                // Run the build command inside isolated chroot/pivot_root
                let pid = unsafe { fork() };
                if pid == 0 {
                    let _ = unsafe { unshare(CLONE_NEWUTS | CLONE_NEWPID | CLONE_NEWNS | CLONE_NEWIPC) };
                    let pid1 = unsafe { fork() };
                    if pid1 == 0 {
                        let c_slash = cstr("/");
                        unsafe {
                            mount(std::ptr::null(), c_slash.as_ptr(), std::ptr::null(), MS_REC | MS_PRIVATE, std::ptr::null());
                        }
                        let old_root = merged_dir.join(".old_root");
                        let _ = fs::create_dir_all(&old_root);
                        unsafe {
                            mount(c_m.as_ptr(), c_m.as_ptr(), std::ptr::null(), MS_BIND | MS_REC, std::ptr::null());
                            syscall(SYS_PIVOT_ROOT, c_m.as_ptr(), cstr(old_root.to_str().unwrap()).as_ptr());
                            chdir(c_slash.as_ptr());
                            umount2(cstr("/.old_root").as_ptr(), MNT_DETACH);
                        }
                        let _ = fs::remove_dir("/.old_root");
                        for (k, _) in env::vars() { env::remove_var(k); }
                        env::set_var("PATH", "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin");
                        for (k, v) in &envs { env::set_var(k, v); }
                        if let Some(wd) = &workdir {
                            let _ = fs::create_dir_all(wd);
                            unsafe { chdir(cstr(wd).as_ptr()); }
                        }
                        let argv = [cstr("/bin/sh"), cstr("-c"), cstr(rest)];
                        let ptrs = [argv[0].as_ptr(), argv[1].as_ptr(), argv[2].as_ptr(), std::ptr::null()];
                        unsafe { execvp(ptrs[0], ptrs.as_ptr()); }
                        std::process::exit(127);
                    }
                    let mut st = 0;
                    unsafe { waitpid(pid1, &mut st, 0); }
                    std::process::exit(if (st & 0x7f) == 0 { (st >> 8) & 0xff } else { 1 });
                }
                let mut st = 0;
                unsafe {
                    waitpid(pid, &mut st, 0);
                    umount2(c_m.as_ptr(), MNT_DETACH);
                }
                let _ = fs::remove_dir_all(&work_dir);
                let _ = fs::remove_dir_all(&merged_dir);
                let code = if (st & 0x7f) == 0 { (st >> 8) & 0xff } else { 1 };
                if code != 0 {
                    let _ = fs::remove_dir_all(&upper_layer);
                    return Err(format!("RUN '{}' failed with exit code {}", rest, code));
                }
            }
            "CMD" => {
                println!("  {}STEP{} CMD {}", YELLOW, RESET, rest);
                if rest.starts_with('[') && rest.ends_with(']') {
                    default_cmd = rest[1..rest.len() - 1]
                        .split(',')
                        .map(|s| s.trim().trim_matches('"').to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                } else {
                    default_cmd = vec!["/bin/sh".into(), "-c".into(), rest.to_string()];
                }
            }
            _ => {}
        }
    }

    if base_layers.is_empty() {
        return Err("Dockerfile missing FROM instruction".into());
    }
    base_layers.push(build_layer_id);

    let (repo, tag, safe) = parse_image_ref(tag_name);
    let img_dir = Path::new(STORE_ROOT).join("images").join(&safe);
    fs::create_dir_all(&img_dir).map_err(|e| e.to_string())?;
    fs::write(img_dir.join("layers.txt"), base_layers.join("\n")).map_err(|e| e.to_string())?;
    fs::write(img_dir.join("ref.txt"), format!("{}:{}", repo, tag)).map_err(|e| e.to_string())?;
    if !envs.is_empty() {
        let env_txt: Vec<String> = envs.iter().map(|(k, v)| format!("{}={}", k, v)).collect();
        fs::write(img_dir.join("env.txt"), env_txt.join("\n")).map_err(|e| e.to_string())?;
    }
    if let Some(wd) = workdir {
        fs::write(img_dir.join("workdir.txt"), wd).map_err(|e| e.to_string())?;
    }
    if !default_cmd.is_empty() {
        fs::write(img_dir.join("cmd.txt"), default_cmd.join("\n")).map_err(|e| e.to_string())?;
    }

    println!(
        "{}Built:{} {}:{} ({} layers) in {:.2}s",
        GREEN,
        RESET,
        repo,
        tag,
        base_layers.len(),
        t0.elapsed().as_secs_f64()
    );
    Ok(())
}

fn cmd_bench(image_ref: &str, runs: usize) -> Result<(), String> {
    let (_, _, safe) = parse_image_ref(image_ref);
    if !Path::new(STORE_ROOT).join("images").join(&safe).exists() {
        cmd_pull(image_ref)?;
    }
    println!(
        "{}[strix-box bench]{} Running {} cold container lifecycles on '{}'...",
        CYAN, RESET, runs, image_ref
    );
    let mut times_ms = Vec::with_capacity(runs);
    for i in 0..runs {
        let t0 = Instant::now();
        let opts = RunOpts {
            image: image_ref.to_string(),
            name: Some(format!("bench-{}", i)),
            mem: Some("64M".into()),
            cpus: Some(1.0),
            pids: 32,
            net_none: true,
            detached: false,
            workdir: None,
            volumes: vec![],
            envs: vec![],
            cmd: vec!["/bin/true".into()],
            quiet: true,
        };
        let code = run_container(&opts)?;
        if code != 0 {
            return Err(format!("bench run {} exited with {}", i, code));
        }
        times_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    times_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let avg = times_ms.iter().sum::<f64>() / times_ms.len() as f64;
    println!(
        "  {}Cold Lifecycle Latency:{} min={:.2}ms | median={:.2}ms | avg={:.2}ms | max={:.2}ms",
        GREEN,
        RESET,
        times_ms[0],
        times_ms[times_ms.len() / 2],
        avg,
        times_ms.last().unwrap()
    );
    println!("  {}Idle Daemon RAM:{}       0.0 MB (daemonless)", GREEN, RESET);
    Ok(())
}

fn usage() {
    println!(
        "{}strix-box v2{} — Daemonless Native OCI Container Engine (Rust / Linux 6.x)\n\n\
         COMMANDS:\n  \
         pull <image[:tag]>                 Pull OCI image from Docker Hub\n  \
         build -t <name[:tag]> [dir]        Build layered image natively from Dockerfile\n  \
         images [--json]                    List cached images\n  \
         run [opts] <image> [cmd...]        Run container (-d detached, --mem, --cpus, -v, -e, -w, --net=none)\n  \
         ps [--json]                        List active/stopped containers\n  \
         exec <container> <cmd...>          Execute command inside running container\n  \
         logs <container>                   Print stdout/stderr of detached container\n  \
         stop <container> | rm <container>  Stop or remove container\n  \
         rmi <image[:tag]>                  Remove cached image metadata\n  \
         bench <image[:tag]> [runs]         Benchmark cold container lifecycle latency",
        BOLD, RESET
    );
}

fn parse_run_args(args: &[String]) -> Result<RunOpts, String> {
    let mut opts = RunOpts {
        image: String::new(),
        name: None,
        mem: None,
        cpus: None,
        pids: 128,
        net_none: false,
        detached: false,
        workdir: None,
        volumes: vec![],
        envs: vec![],
        cmd: vec![],
        quiet: false,
    };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if !opts.image.is_empty() {
            opts.cmd = args[i..].to_vec();
            break;
        }
        match a.as_str() {
            "-d" | "--detach" => opts.detached = true,
            "--fcc" => {
                opts.envs.push(("ANTHROPIC_BASE_URL".into(), "http://127.0.0.1:8082".into()));
                opts.envs.push(("ANTHROPIC_API_KEY".into(), "fcc-local".into()));
                opts.envs.push(("OPENAI_BASE_URL".into(), "http://127.0.0.1:8082/v1".into()));
                opts.envs.push(("OPENAI_API_KEY".into(), "fcc-local".into()));
            }
            "--name" => {
                i += 1;
                opts.name = Some(args.get(i).ok_or("--name requires value")?.clone());
            }
            "--mem" | "--memory" | "-m" => {
                i += 1;
                opts.mem = Some(args.get(i).ok_or("--mem requires value")?.clone());
            }
            "--cpus" => {
                i += 1;
                let v = args.get(i).ok_or("--cpus requires value")?;
                opts.cpus = Some(v.parse::<f64>().map_err(|_| "invalid --cpus")?);
            }
            "--pids" | "--pids-limit" => {
                i += 1;
                let v = args.get(i).ok_or("--pids requires value")?;
                opts.pids = v.parse::<u32>().map_err(|_| "invalid --pids")?;
            }
            "--net=none" | "--network=none" => opts.net_none = true,
            "--rm" | "--init" | "-i" | "-t" | "-it" | "-ti" | "--interactive" | "--tty" => {}
            "-p" | "--publish" => {
                i += 1;
                let _ = args.get(i);
            }
            "--network" | "--net" => {
                i += 1;
                if args.get(i).map(|s| s.as_str()) == Some("none") {
                    opts.net_none = true;
                }
            }
            "-w" | "--workdir" => {
                i += 1;
                opts.workdir = Some(args.get(i).ok_or("-w requires value")?.clone());
            }
            "-v" | "--volume" => {
                i += 1;
                let spec = args.get(i).ok_or("-v requires host:container")?;
                let (h, c) = spec.split_once(':').ok_or("-v format must be host:container")?;
                opts.volumes.push((h.to_string(), c.to_string()));
            }
            "-e" | "--env" => {
                i += 1;
                let kv = args.get(i).ok_or("-e requires KEY=VAL")?;
                let (k, v) = kv.split_once('=').ok_or("-e format must be KEY=VAL")?;
                opts.envs.push((k.to_string(), v.to_string()));
            }
            other if other.starts_with('-') => {
                return Err(format!("Unknown option: {}", other));
            }
            img => {
                opts.image = img.to_string();
            }
        }
        i += 1;
    }
    if opts.image.is_empty() {
        return Err("Missing <image> argument".into());
    }
    Ok(opts)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let res = match args.first().map(|s| s.as_str()) {
        Some("version") | Some("--version") | Some("-v") => {
            println!("strix-box 0.2.0 (daemonless OCI runtime + Dockerfile builder — 0 MB idle RAM)");
            Ok(())
        }
        Some("info") => {
            println!("Runtime: strix-box 0.2.0 (namespaces + OverlayFS + cgroups v2 + pivot_root + Dockerfile builder)");
            println!("Daemon:  None (0.0 MB idle RAM)");
            println!("Store:   {}", STORE_ROOT);
            Ok(())
        }
        Some("pull") => match args.get(1) {
            Some(img) => cmd_pull(img),
            None => Err("Usage: strix-box pull <image[:tag]>".into()),
        },
        Some("build") => {
            let mut tag = String::new();
            let mut dir = ".".to_string();
            let mut i = 1;
            while i < args.len() {
                if args[i] == "-t" || args[i] == "--tag" {
                    i += 1;
                    if let Some(t) = args.get(i) {
                        tag = t.clone();
                    }
                } else if !args[i].starts_with('-') {
                    dir = args[i].clone();
                }
                i += 1;
            }
            if tag.is_empty() {
                Err("Usage: strix-box build -t <name[:tag]> [context_dir]".into())
            } else {
                cmd_build(&tag, &dir)
            }
        }
        Some("images") => cmd_images(args.iter().any(|a| a == "--json")),
        Some("ps") => cmd_ps(args.iter().any(|a| a == "--json")),
        Some("logs") => match args.get(1) {
            Some(id) => cmd_logs(id),
            None => Err("Usage: strix-box logs <container>".into()),
        },
        Some("exec") => match args.get(1) {
            Some(id) => match cmd_exec(id, &args[2..]) {
                Ok(c) => std::process::exit(c),
                Err(e) => Err(e),
            },
            None => Err("Usage: strix-box exec <container> <cmd...>".into()),
        },
        Some("stop") => match args.get(1) {
            Some(id) => cmd_stop(id, false),
            None => Err("Usage: strix-box stop <container>".into()),
        },
        Some("rm") => match args.get(1) {
            Some(id) => cmd_stop(id, true),
            None => Err("Usage: strix-box rm <container>".into()),
        },
        Some("rmi") => match args.get(1) {
            Some(img) => cmd_rmi(img),
            None => Err("Usage: strix-box rmi <image[:tag]>".into()),
        },
        Some("bench") => match args.get(1) {
            Some(img) => {
                let n = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10);
                cmd_bench(img, n)
            }
            None => Err("Usage: strix-box bench <image[:tag]> [runs]".into()),
        },
        Some("run") => match parse_run_args(&args[1..]) {
            Ok(opts) => match run_container(&opts) {
                Ok(code) => std::process::exit(code),
                Err(e) => Err(e),
            },
            Err(e) => Err(e),
        },
        _ => {
            usage();
            Ok(())
        }
    };

    if let Err(e) = res {
        eprintln!("{}[strix-box error]{} {}", RED, RESET, e);
        std::process::exit(1);
    }
}
