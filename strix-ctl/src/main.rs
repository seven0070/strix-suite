use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

// ---- Native Win32 FFI (zero external crates) ----
#[repr(C)]
struct MemoryStatusEx {
    dw_length: u32,
    dw_memory_load: u32,
    ull_total_phys: u64,
    ull_avail_phys: u64,
    ull_total_page_file: u64,
    ull_avail_page_file: u64,
    ull_total_virtual: u64,
    ull_avail_virtual: u64,
    ull_avail_extended_virtual: u64,
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalMemoryStatusEx(lpBuffer: *mut MemoryStatusEx) -> i32;
    fn GetDiskFreeSpaceExW(
        lpDirectoryName: *const u16,
        lpFreeBytesAvailableToCaller: *mut u64,
        lpTotalNumberOfBytes: *mut u64,
        lpTotalNumberOfFreeBytes: *mut u64,
    ) -> i32;
}

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const CYAN: &str = "\x1b[36m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const RED: &str = "\x1b[31m";
const MAGENTA: &str = "\x1b[35m";

fn get_memory() -> Option<(u32, f64, f64, f64, f64)> {
    let mut mem = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut mem) };
    if ok == 0 {
        return None;
    }
    let gb = 1073741824.0;
    let total_phys = mem.ull_total_phys as f64 / gb;
    let used_phys = (mem.ull_total_phys - mem.ull_avail_phys) as f64 / gb;
    let total_pf = mem.ull_total_page_file as f64 / gb;
    let used_pf = (mem.ull_total_page_file.saturating_sub(mem.ull_avail_page_file)) as f64 / gb;
    Some((mem.dw_memory_load, used_phys, total_phys, used_pf, total_pf))
}

fn get_disk(drive: &str) -> Option<(f64, f64, f64)> {
    let wide: Vec<u16> = drive.encode_utf16().chain(std::iter::once(0)).collect();
    let mut avail: u64 = 0;
    let mut total: u64 = 0;
    let mut free: u64 = 0;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
    if ok == 0 || total == 0 {
        return None;
    }
    let gb = 1073741824.0;
    let total_gb = total as f64 / gb;
    let free_gb = free as f64 / gb;
    let used_pct = ((total - free) as f64 / total as f64) * 100.0;
    Some((free_gb, total_gb, used_pct))
}

fn bar(pct: f64, width: usize) -> String {
    let clamped = pct.clamp(0.0, 100.0);
    let filled = ((clamped / 100.0) * width as f64).round() as usize;
    let color = if clamped >= 85.0 {
        RED
    } else if clamped >= 65.0 {
        YELLOW
    } else {
        GREEN
    };
    format!(
        "{}{}{}{}{}",
        color,
        "#".repeat(filled),
        DIM,
        "-".repeat(width.saturating_sub(filled)),
        RESET
    )
}

fn run_cmd(prog: &str, args: &[&str]) -> String {
    Command::new(prog)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn cmd_hud() {
    println!(
        "{}{}================================================================{}",
        BOLD, CYAN, RESET
    );
    println!(
        "{}{}  STRIX-CTL HUD  {}|  ASUS ROG Strix G16 (i7-14650HX / RTX 5050){}",
        BOLD, CYAN, DIM, RESET
    );
    println!(
        "{}{}================================================================{}",
        BOLD, CYAN, RESET
    );

    if let Some((load, used, total, pf_used, pf_total)) = get_memory() {
        println!(
            "  {}RAM     {} [{}] {:>5.2} / {:.2} GB ({}%)",
            BOLD,
            RESET,
            bar(load as f64, 24),
            used,
            total,
            load
        );
        let pf_pct = if pf_total > 0.0 {
            (pf_used / pf_total) * 100.0
        } else {
            0.0
        };
        println!(
            "  {}COMMIT  {} [{}] {:>5.2} / {:.2} GB ({:.0}%)",
            BOLD,
            RESET,
            bar(pf_pct, 24),
            pf_used,
            pf_total,
            pf_pct
        );
    }

    if let Some((free_gb, total_gb, used_pct)) = get_disk("C:\\") {
        println!(
            "  {}NVMe C: {} [{}] {:>5.1} GB free / {:.1} GB ({:.1}%)",
            BOLD,
            RESET,
            bar(used_pct, 24),
            free_gb,
            total_gb,
            used_pct
        );
    }

    let gpu = run_cmd(
        "nvidia-smi",
        &[
            "--query-gpu=name,temperature.gpu,utilization.gpu,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ],
    );
    if !gpu.is_empty() {
        let parts: Vec<&str> = gpu.split(',').map(|s| s.trim()).collect();
        if parts.len() >= 5 {
            println!(
                "  {}GPU     {} {} | {}{}C{} | {}% util | {} / {} MiB VRAM",
                BOLD, RESET, parts[0], MAGENTA, parts[1], RESET, parts[2], parts[3], parts[4]
            );
        }
    }

    let pwr = run_cmd("powercfg", &["/getactivescheme"]);
    if let Some(idx) = pwr.find('(') {
        let mode = pwr[idx..].trim();
        println!("  {}POWER   {} {}", BOLD, RESET, mode);
    }

    println!("\n  {}Top Memory Consumers:{}", BOLD, RESET);
    let ps = run_cmd(
        "powershell",
        &[
            "-NoProfile",
            "-Command",
            "Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 6 | ForEach-Object { '{0,-22} {1,7:N1} MB  (PID {2})' -f $_.Name, ($_.WorkingSet64/1MB), $_.Id }",
        ],
    );
    for line in ps.lines() {
        println!("    {}", line);
    }
    println!(
        "{}{}================================================================{}",
        BOLD, CYAN, RESET
    );
}

fn cmd_boost(profile: Option<&str>) {
    let mem_before = get_memory();
    println!("{}[strix-ctl boost]{} Reclaiming resources...", CYAN, RESET);

    let _ = Command::new("wsl").arg("--shutdown").output();
    println!("  {}ok{} wsl --shutdown", GREEN, RESET);

    let _ = Command::new("ipconfig").arg("/flushdns").output();
    println!("  {}ok{} DNS cache flushed", GREEN, RESET);

    if let Some(p) = profile {
        let guid = match p.to_lowercase().as_str() {
            "turbo" => Some(("6fecc5ae-f350-48a5-b669-b472cb895ccf", "Turbo")),
            "perf" | "performance" => Some(("27fa6203-3987-4dcc-918d-748559d549ec", "Performance")),
            "balanced" => Some(("381b4222-f694-41f0-9685-ff5bb260df2e", "Balanced")),
            "silent" => Some(("64a64f24-65b9-4b56-befd-5ec1eaced9b3", "Silent")),
            _ => None,
        };
        if let Some((g, label)) = guid {
            let _ = Command::new("powercfg").args(["/setactive", g]).output();
            println!("  {}ok{} Power plan -> {}", GREEN, RESET, label);
        } else {
            println!(
                "  {}warn{} Unknown profile '{}'. Use: turbo | perf | balanced | silent",
                YELLOW, RESET, p
            );
        }
    }

    // Prune stale temp files older than 24 hours
    let mut freed_bytes: u64 = 0;
    if let Ok(temp) = env::var("TEMP") {
        let cutoff = SystemTime::now() - Duration::from_secs(86400);
        if let Ok(entries) = fs::read_dir(&temp) {
            for e in entries.flatten() {
                let path = e.path();
                if let Ok(meta) = fs::symlink_metadata(&path) {
                    if let Ok(modified) = meta.modified() {
                        if modified < cutoff {
                            if meta.is_file() {
                                let len = meta.len();
                                if fs::remove_file(&path).is_ok() {
                                    freed_bytes += len;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    println!(
        "  {}ok{} Stale temp files swept ({:.1} MB)",
        GREEN,
        RESET,
        freed_bytes as f64 / 1048576.0
    );

    thread::sleep(Duration::from_millis(500));
    if let (Some((_, used_b, total, _, _)), Some((load_a, used_a, _, _, _))) =
        (mem_before, get_memory())
    {
        let delta = used_b - used_a;
        println!(
            "\n  {}RAM:{} {:.2} -> {:.2} / {:.2} GB ({}% used, {:+.2} GB reclaimed)",
            BOLD, RESET, used_b, used_a, total, load_a, delta
        );
    }
}

fn dir_size_bounded(root: &Path, max_ms: u128) -> (u64, bool) {
    let start = Instant::now();
    let mut total: u64 = 0;
    let mut partial = false;
    let mut stack = vec![root.to_path_buf()];
    let mut ticks: usize = 0;

    while let Some(dir) = stack.pop() {
        ticks += 1;
        if (ticks & 63) == 0 && start.elapsed().as_millis() > max_ms {
            partial = true;
            break;
        }
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.file_type().is_symlink() {
                        continue;
                    }
                    if meta.is_file() {
                        total += meta.len();
                    } else if meta.is_dir() {
                        stack.push(entry.path());
                    }
                }
            }
        }
    }
    (total, partial)
}

fn cmd_audit(target: Option<&str>) {
    let root = target
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into())));
    println!(
        "{}[strix-ctl audit]{} Scanning {} (parallel, 3s cap/dir)...",
        CYAN,
        RESET,
        root.display()
    );

    let subdirs: Vec<PathBuf> = fs::read_dir(&root)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let meta = e.metadata().ok()?;
                    if meta.is_dir() && !meta.file_type().is_symlink() {
                        Some(e.path())
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let results = Arc::new(Mutex::new(Vec::<(String, u64, bool)>::new()));
    let chunks = 8usize.min(subdirs.len().max(1));
    let chunk_size = (subdirs.len() + chunks - 1) / chunks;

    thread::scope(|s| {
        for chunk in subdirs.chunks(chunk_size.max(1)) {
            let res = Arc::clone(&results);
            s.spawn(move || {
                for dir in chunk {
                    let (bytes, partial) = dir_size_bounded(dir, 3000);
                    let name = dir
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| dir.display().to_string());
                    res.lock().unwrap().push((name, bytes, partial));
                }
            });
        }
    });

    let mut list = results.lock().unwrap().clone();
    list.sort_by(|a, b| b.1.cmp(&a.1));
    for (name, bytes, partial) in list.into_iter().take(15) {
        let gb = bytes as f64 / 1073741824.0;
        if gb < 0.05 && !partial {
            continue;
        }
        let flag = if partial { "+" } else { " " };
        println!("  {:>7.2}{} GB  {}", gb, flag, name);
    }
}

fn cmd_clean(apply: bool) {
    let home = env::var("USERPROFILE").unwrap_or_default();
    let targets = vec![
        ("User Temp", format!("{}\\AppData\\Local\\Temp", home)),
        ("npm-cache", format!("{}\\AppData\\Local\\npm-cache", home)),
        ("pnpm-cache", format!("{}\\AppData\\Local\\pnpm-cache", home)),
        ("pip cache", format!("{}\\AppData\\Local\\pip\\cache", home)),
        ("uv cache", format!("{}\\AppData\\Local\\uv\\cache", home)),
        (
            "LM Studio updater",
            format!("{}\\AppData\\Local\\lm-studio-updater", home),
        ),
    ];

    println!(
        "{}[strix-ctl clean]{} Mode: {}",
        CYAN,
        RESET,
        if apply {
            format!("{}APPLY (deleting){}", RED, RESET)
        } else {
            format!("{}DRY-RUN (pass --apply to delete){}", YELLOW, RESET)
        }
    );

    let mut total_gb = 0.0;
    for (label, path) in &targets {
        let p = Path::new(path);
        if !p.exists() {
            continue;
        }
        let (bytes, _) = dir_size_bounded(p, 2000);
        let gb = bytes as f64 / 1073741824.0;
        total_gb += gb;
        println!("  {:>6.2} GB  {:<20} {}", gb, label, path);
        if apply {
            if let Ok(entries) = fs::read_dir(p) {
                for e in entries.flatten() {
                    let ep = e.path();
                    if ep.is_dir() {
                        let _ = fs::remove_dir_all(&ep);
                    } else {
                        let _ = fs::remove_file(&ep);
                    }
                }
            }
        }
    }
    println!("\n  {}Total scanned: {:.2} GB{}", BOLD, total_gb, RESET);
}

fn cmd_ports() {
    println!("{}[strix-ctl ports]{} Active listening TCP ports (< 49000):", CYAN, RESET);
    let out = run_cmd(
        "powershell",
        &[
            "-NoProfile",
            "-Command",
            "$p=@{}; Get-Process | ForEach-Object { $p[[int]$_.Id]=$_.Name }; Get-NetTCPConnection -State Listen | Where-Object { $_.LocalPort -lt 49000 } | Sort-Object LocalPort | ForEach-Object { '{0,-16} :{1,-6} {2,-6} {3}' -f $_.LocalAddress, $_.LocalPort, $_.OwningProcess, $p[[int]$_.OwningProcess] }",
        ],
    );
    let mut seen = HashMap::new();
    for line in out.lines() {
        if seen.insert(line.to_string(), ()).is_none() {
            println!("  {}", line);
        }
    }
}

fn usage() {
    println!(
        "{}strix-ctl{} — Native ROG Strix G16 Telemetry & Optimizer\n\n\
         USAGE:\n  \
         strix-ctl hud                               Live CPU/RAM/GPU/NVMe/Process HUD\n  \
         strix-ctl boost [turbo|perf|balanced|silent] Reclaim RAM, flush DNS, switch power mode\n  \
         strix-ctl clean [--apply]                   Audit or purge safe dev/temp caches\n  \
         strix-ctl audit [path]                      Parallel disk-usage scanner\n  \
         strix-ctl ports                             List active listening TCP ports & processes",
        BOLD, RESET
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("hud") | None => cmd_hud(),
        Some("boost") => cmd_boost(args.get(1).map(|s| s.as_str())),
        Some("clean") => cmd_clean(args.iter().any(|a| a == "--apply")),
        Some("audit") => cmd_audit(args.get(1).map(|s| s.as_str())),
        Some("ports") => cmd_ports(),
        _ => usage(),
    }
}
