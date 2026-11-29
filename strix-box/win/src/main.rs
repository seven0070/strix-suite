use std::env;
use std::process::{Command, Stdio};

fn win_to_wsl_path(p: &str) -> String {
    // Convert C:\foo\bar -> /mnt/c/foo/bar
    let bytes = p.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let rest = p[2..].replace('\\', "/");
        format!("/mnt/{}{}", drive, rest)
    } else {
        p.to_string()
    }
}

fn translate_volume(spec: &str) -> String {
    // Handle C:\host\dir:/container/dir (skip the Windows drive colon at index 1)
    let bytes = spec.as_bytes();
    let split_pos = if bytes.len() >= 2 && bytes[1] == b':' {
        spec[2..].find(':').map(|i| i + 2)
    } else {
        spec.find(':')
    };
    if let Some(pos) = split_pos {
        let host = win_to_wsl_path(&spec[..pos]);
        let cont = &spec[pos + 1..];
        format!("{}:{}", host, cont)
    } else {
        spec.to_string()
    }
}

fn main() {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let mut forwarded = Vec::with_capacity(raw_args.len());
    let mut next_is_vol = false;

    let is_build = raw_args.first().map(|s| s.as_str()) == Some("build");
    for a in raw_args {
        if next_is_vol {
            forwarded.push(translate_volume(&a));
            next_is_vol = false;
        } else if a == "-v" || a == "--volume" {
            forwarded.push(a);
            next_is_vol = true;
        } else if is_build && a.len() >= 2 && a.as_bytes()[1] == b':' {
            forwarded.push(win_to_wsl_path(&a));
        } else {
            forwarded.push(a);
        }
    }

    let status = Command::new("wsl.exe")
        .args(["-d", "Ubuntu", "-u", "root", "--", "/usr/local/bin/strix-box"])
        .args(&forwarded)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status();

    match status {
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("[strix-box] Failed to invoke WSL2 Ubuntu: {}", e);
            std::process::exit(1);
        }
    }
}
