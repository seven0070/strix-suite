use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BoxImage {
    pub image: String,
    pub layers: usize,
    pub mb: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BoxContainer {
    pub id: String,
    pub image: String,
    pub pid: i32,
    pub status: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct LocalPort {
    pub port: u16,
    pub process: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BoxDeckData {
    pub images: Vec<BoxImage>,
    pub containers: Vec<BoxContainer>,
    pub ports: Vec<LocalPort>,
}

fn strix_box_exe() -> String {
    std::env::var("USERPROFILE")
        .map(|u| format!("{}\\.local\\bin\\strix-box.exe", u))
        .unwrap_or_else(|_| "strix-box.exe".into())
}

pub fn fetch_deck() -> BoxDeckData {
    let exe = strix_box_exe();

    let images = Command::new(&exe)
        .args(["images", "--json"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice::<Vec<BoxImage>>(&o.stdout).ok())
        .unwrap_or_default();

    let containers = Command::new(&exe)
        .args(["ps", "--json"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice::<Vec<BoxContainer>>(&o.stdout).ok())
        .unwrap_or_default();

    let ps_out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "$p=@{}; Get-Process | ForEach-Object { $p[[int]$_.Id]=$_.Name }; Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | Where-Object { $_.LocalAddress -eq '127.0.0.1' -and $_.LocalPort -lt 49000 } | Sort-Object LocalPort -Unique | ForEach-Object { '{0}|{1}' -f $_.LocalPort, $p[[int]$_.OwningProcess] }",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();

    let mut ports = Vec::new();
    for line in ps_out.lines() {
        if let Some((pstr, proc_name)) = line.split_once('|') {
            if let Ok(port) = pstr.trim().parse::<u16>() {
                let pname = proc_name.trim().to_string();
                if !pname.is_empty() && !pname.starts_with("Armoury") && !pname.starts_with("ROG") && !pname.starts_with("Asus") && !pname.starts_with("Aac") && !pname.starts_with("asus_") {
                    ports.push(LocalPort { port, process: pname });
                }
            }
        }
    }

    BoxDeckData {
        images,
        containers,
        ports,
    }
}

pub fn run_box_cmd(raw_args: &str) -> String {
    let exe = strix_box_exe();
    let parts: Vec<&str> = raw_args.split_whitespace().collect();
    if parts.is_empty() {
        return "Empty command".into();
    }
    match Command::new(&exe)
        .args(&parts)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            let err = String::from_utf8_lossy(&o.stderr);
            if !err.trim().is_empty() {
                if !s.is_empty() {
                    s.push('\n');
                }
                s.push_str(&err);
            }
            if s.trim().is_empty() {
                format!("Exit code: {}", o.status.code().unwrap_or(0))
            } else {
                s
            }
        }
        Err(e) => format!("Failed running strix-box: {}", e),
    }
}

pub fn fcc_is_running() -> bool {
    std::net::TcpStream::connect_timeout(
        &"127.0.0.1:8082".parse().unwrap(),
        std::time::Duration::from_millis(180),
    )
    .is_ok()
}

pub fn ensure_fcc_running() -> Result<String, String> {
    if fcc_is_running() {
        return Ok("http://127.0.0.1:8082".into());
    }
    let fcc_exe = std::env::var("USERPROFILE")
        .map(|u| format!("{}\\.local\\bin\\fcc-server.exe", u))
        .unwrap_or_else(|_| "fcc-server.exe".into());
    Command::new(&fcc_exe)
        .env("OPEN_ADMIN_BROWSER", "false")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to start fcc-server: {}", e))?;

    for _ in 0..35 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if fcc_is_running() {
            return Ok("http://127.0.0.1:8082".into());
        }
    }
    Ok("http://127.0.0.1:8082".into())
}

pub fn launch_fcc_claude_terminal() {
    let _ = Command::new("powershell")
        .args([
            "-NoExit",
            "-Command",
            "Write-Host 'Starting Free Claude Code (fcc-claude)...' -ForegroundColor Cyan; fcc-claude",
        ])
        .spawn();
}
