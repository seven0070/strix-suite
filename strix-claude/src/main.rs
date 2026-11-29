#![windows_subsystem = "windows"]

use std::net::TcpStream;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Theme, WindowBuilder},
};
use wry::{
    dpi::{LogicalPosition, LogicalSize as WrySize},
    Rect, WebContext, WebViewBuilder,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const BAR_H: f64 = 40.0;
const FCC_URL: &str = "http://127.0.0.1:8082";

#[derive(Debug)]
enum AppEvent {
    FccReady,
    Ipc(String),
}

const BAR_HTML: &str = r##"<!DOCTYPE html>
<html>
<head><meta charset="utf-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; user-select: none; }
  html, body {
    height: 40px; background: #090b10; color: #e6edf7;
    font-family: 'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif;
    display: flex; align-items: center; justify-content: space-between;
    padding: 0 12px; border-bottom: 1px solid #1f2738; overflow: hidden;
  }
  .left, .right { display: flex; align-items: center; gap: 8px; }
  .brand { font-weight: 800; font-size: 12px; letter-spacing: 1.4px; color: #f472b6; }
  .status { font-size: 11px; color: #7f8ca8; display: inline-flex; align-items: center; gap: 5px; }
  .dot { width: 7px; height: 7px; border-radius: 50%; background: #fbbf24; }
  .dot.on { background: #34d399; box-shadow: 0 0 8px rgba(52,211,153,0.6); }
  .btn {
    height: 26px; padding: 0 10px; border-radius: 6px; border: 1px solid #232b3e;
    background: #131722; color: #cbd5e1; font-size: 11px; font-weight: 600;
    cursor: pointer; transition: all 0.12s;
  }
  .btn:hover { border-color: #38bdf8; color: #38bdf8; }
  .btn.pink { border-color: rgba(244,114,182,0.4); color: #f472b6; }
  .btn.pink:hover { background: rgba(244,114,182,0.14); }
</style>
</head>
<body>
  <div class="left">
    <span class="brand">STRIX CLAUDE</span>
    <span class="status"><i class="dot" id="dot"></i><span id="st">Starting FCC :8082...</span></span>
  </div>
  <div class="right">
    <button class="btn" onclick="window.ipc.postMessage('home')">Home</button>
    <button class="btn" onclick="window.ipc.postMessage('reload')">Reload</button>
    <button class="btn pink" onclick="window.ipc.postMessage('claude_term')">Launch fcc-claude CLI</button>
    <button class="btn" onclick="window.ipc.postMessage('open_browser')">Open in Strix Browser</button>
    <button class="btn" onclick="window.ipc.postMessage('restart_fcc')">Restart Server</button>
  </div>
<script>
  window.__setReady = (ok) => {
    document.getElementById('dot').className = ok ? 'dot on' : 'dot';
    document.getElementById('st').textContent = ok ? 'FCC Online :8082' : 'Starting FCC :8082...';
  };
</script>
</body>
</html>
"##;

const SPLASH_HTML: &str = r##"<!DOCTYPE html>
<html>
<head><meta charset="utf-8" />
<style>
  body {
    margin: 0; height: 100vh; background: radial-gradient(ellipse at top, #17132b 0%, #090b10 70%);
    color: #e6edf7; font-family: 'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif;
    display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 14px;
  }
  .t { font-size: 26px; font-weight: 800; letter-spacing: 3px; color: #f472b6; }
  .s { font-size: 13px; color: #8c9ab5; }
  .spin {
    width: 28px; height: 28px; border-radius: 50%;
    border: 3px solid #232b3e; border-top-color: #f472b6;
    animation: sp 0.8s linear infinite;
  }
  @keyframes sp { to { transform: rotate(360deg); } }
</style>
</head>
<body>
  <div class="spin"></div>
  <div class="t">STRIX CLAUDE</div>
  <div class="s">Warming up local Free Claude Code server on 127.0.0.1:8082...</div>
</body>
</html>
"##;

fn fcc_alive() -> bool {
    TcpStream::connect_timeout(&"127.0.0.1:8082".parse().unwrap(), Duration::from_millis(180)).is_ok()
}

fn start_fcc_server() {
    if fcc_alive() {
        return;
    }
    let exe = std::env::var("USERPROFILE")
        .map(|u| format!("{}\\.local\\bin\\fcc-server.exe", u))
        .unwrap_or_else(|_| "fcc-server.exe".into());
    let _ = Command::new(&exe)
        .env("OPEN_ADMIN_BROWSER", "false")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

fn main() {
    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("Strix Claude — Free Claude Code")
        .with_inner_size(LogicalSize::new(1360.0, 880.0))
        .with_theme(Some(Theme::Dark))
        .build(&event_loop)
        .expect("Failed to create Strix Claude window");

    let profile_dir = std::env::var("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("StrixClaude").join("profile"))
        .unwrap_or_else(|_| PathBuf::from("strix-claude-profile"));
    let _ = std::fs::create_dir_all(&profile_dir);
    let mut ctx = WebContext::new(Some(profile_dir));

    let sz = window.inner_size().to_logical::<f64>(window.scale_factor());

    let proxy_ipc = proxy.clone();
    let bar_wv = WebViewBuilder::with_web_context(&mut ctx)
        .with_bounds(Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: WrySize::new(sz.width, BAR_H).into(),
        })
        .with_html(BAR_HTML)
        .with_ipc_handler(move |req| {
            let _ = proxy_ipc.send_event(AppEvent::Ipc(req.body().to_string()));
        })
        .build_as_child(&window)
        .expect("Failed to create header bar");

    let content_wv = WebViewBuilder::with_web_context(&mut ctx)
        .with_bounds(Rect {
            position: LogicalPosition::new(0.0, BAR_H).into(),
            size: WrySize::new(sz.width, (sz.height - BAR_H).max(100.0)).into(),
        })
        .with_devtools(true)
        .with_html(SPLASH_HTML)
        .build_as_child(&window)
        .expect("Failed to create content view");

    // Background thread starts fcc-server and notifies UI as soon as :8082 is listening
    let proxy_boot = proxy.clone();
    thread::spawn(move || {
        start_fcc_server();
        for _ in 0..50 {
            if fcc_alive() {
                let _ = proxy_boot.send_event(AppEvent::FccReady);
                return;
            }
            thread::sleep(Duration::from_millis(200));
        }
        let _ = proxy_boot.send_event(AppEvent::FccReady);
    });

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                let s = window.inner_size().to_logical::<f64>(window.scale_factor());
                let _ = bar_wv.set_bounds(Rect {
                    position: LogicalPosition::new(0.0, 0.0).into(),
                    size: WrySize::new(s.width, BAR_H).into(),
                });
                let _ = content_wv.set_bounds(Rect {
                    position: LogicalPosition::new(0.0, BAR_H).into(),
                    size: WrySize::new(s.width, (s.height - BAR_H).max(100.0)).into(),
                });
            }
            Event::UserEvent(AppEvent::FccReady) => {
                let _ = bar_wv.evaluate_script("window.__setReady(true);");
                let _ = content_wv.load_url(FCC_URL);
            }
            Event::UserEvent(AppEvent::Ipc(cmd)) => match cmd.as_str() {
                "home" => { let _ = content_wv.load_url(FCC_URL); }
                "reload" => { let _ = content_wv.evaluate_script("location.reload();"); }
                "claude_term" => {
                    let _ = Command::new("powershell")
                        .args(["-NoExit", "-Command", "fcc-claude"])
                        .spawn();
                }
                "open_browser" => {
                    let exe = std::env::var("USERPROFILE")
                        .map(|u| format!("{}\\.local\\bin\\strix-browser.exe", u))
                        .unwrap_or_else(|_| "strix-browser.exe".into());
                    let _ = Command::new(exe).arg(FCC_URL).spawn();
                }
                "restart_fcc" => {
                    let _ = bar_wv.evaluate_script("window.__setReady(false);");
                    let _ = content_wv.load_html(SPLASH_HTML);
                    let p = proxy.clone();
                    thread::spawn(move || {
                        let _ = Command::new("taskkill")
                            .args(["/IM", "fcc-server.exe", "/F"])
                            .creation_flags(CREATE_NO_WINDOW)
                            .output();
                        thread::sleep(Duration::from_millis(400));
                        start_fcc_server();
                        for _ in 0..50 {
                            if fcc_alive() {
                                let _ = p.send_event(AppEvent::FccReady);
                                return;
                            }
                            thread::sleep(Duration::from_millis(200));
                        }
                        let _ = p.send_event(AppEvent::FccReady);
                    });
                }
                _ => {}
            },
            _ => {}
        }
    });
}
