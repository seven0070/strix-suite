#![windows_subsystem = "windows"]

mod adblock;
mod box_bridge;
mod plugins;
mod storage;
mod telemetry;
mod ui;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Theme, Window, WindowBuilder},
};
use wry::{
    dpi::{LogicalPosition, LogicalSize as WrySize},
    Rect, WebContext, WebView, WebViewBuilder,
};

const CHROME_HEIGHT: f64 = 88.0;
const AUTO_SLEEP_SECS: u64 = 300;

#[derive(Debug)]
enum UserEvent {
    Ipc(String),
    TelemetryTick(telemetry::Telemetry),
    SleepSweep,
    TitleChanged(usize, String),
    UrlChanged(usize, String),
    BoxDeckReady(box_bridge::BoxDeckData),
    BoxCmdOutput(String),
    FccReady(Result<String, String>),
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum IpcMsg {
    #[serde(rename = "navigate")]
    Navigate { url: String },
    #[serde(rename = "new_tab")]
    NewTab {
        url: String,
        #[serde(default)]
        container: Option<String>,
    },
    #[serde(rename = "switch_tab")]
    SwitchTab { id: usize },
    #[serde(rename = "close_tab")]
    CloseTab { id: usize },
    #[serde(rename = "close_active")]
    CloseActive,
    #[serde(rename = "back")]
    Back,
    #[serde(rename = "forward")]
    Forward,
    #[serde(rename = "reload")]
    Reload,
    #[serde(rename = "toggle_split")]
    ToggleSplit,
    #[serde(rename = "sleep_others")]
    SleepOthers,
    #[serde(rename = "toggle_adblock")]
    ToggleAdblock,
    #[serde(rename = "toggle_bookmark")]
    ToggleBookmark,
    #[serde(rename = "get_library")]
    GetLibrary,
    #[serde(rename = "overlay_open")]
    OverlayOpen,
    #[serde(rename = "overlay_close")]
    OverlayClose,
    #[serde(rename = "find_in_page")]
    FindInPage { query: String },
    #[serde(rename = "zoom")]
    Zoom { delta: f64 },
    #[serde(rename = "box_refresh")]
    BoxRefresh,
    #[serde(rename = "box_run")]
    BoxRun { cmd: String },
    #[serde(rename = "fcc_open")]
    FccOpen,
    #[serde(rename = "fcc_claude_term")]
    FccClaudeTerm,
    #[serde(rename = "plugin_clone")]
    PluginClone,
    #[serde(rename = "plugin_clone_result")]
    PluginCloneResult { host: String, html: String },
    #[serde(rename = "plugin_extract")]
    PluginExtract,
    #[serde(rename = "plugin_extract_result")]
    PluginExtractResult { data: serde_json::Value },
    #[serde(rename = "plugin_reader")]
    PluginReader,
    #[serde(rename = "plugin_xray")]
    PluginXray,
    #[serde(rename = "plugin_toast")]
    PluginToast { msg: String },
    #[serde(rename = "shortcut")]
    Shortcut { key: String },
}

#[derive(Serialize)]
struct TabDto {
    id: usize,
    title: String,
    url: String,
    container: String,
    sleeping: bool,
}

#[derive(Serialize)]
struct StateDto {
    tabs: Vec<TabDto>,
    active_id: usize,
    secondary_id: usize,
    active_url: String,
    bookmarked: bool,
    split: bool,
    adblock: bool,
    blocked_count: usize,
}

struct Tab {
    id: usize,
    title: String,
    url: String,
    container: String,
    zoom: f64,
    webview: Option<WebView>,
    burner_ctx: Option<WebContext>,
    burner_dir: Option<PathBuf>,
    last_active: Instant,
}

fn wipe_stale_burners() {
    if let Ok(temp) = std::env::var("TEMP") {
        if let Ok(rd) = std::fs::read_dir(&temp) {
            for e in rd.flatten() {
                if let Some(name) = e.file_name().to_str() {
                    if name.starts_with("strix-burner-") {
                        let _ = std::fs::remove_dir_all(e.path());
                    }
                }
            }
        }
    }
}

fn normalize_url(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() || s == "strix://newtab" {
        return "strix://newtab".into();
    }
    if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("file://") {
        return s.into();
    }
    if s.starts_with("localhost") || s.starts_with("127.0.0.1") {
        return format!("http://{}", s);
    }
    if s.contains('.') && !s.contains(' ') {
        return format!("https://{}", s);
    }
    let encoded: String = s
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".into(),
            _ => format!("%{:02X}", b),
        })
        .collect();
    format!("https://duckduckgo.com/?q={}", encoded)
}

fn make_tab_webview(
    window: &Window,
    ctx: &mut WebContext,
    id: usize,
    url: &str,
    bounds: Rect,
    proxy: EventLoopProxy<UserEvent>,
    adblock_on: Arc<AtomicBool>,
    blocked_count: Arc<AtomicUsize>,
) -> WebView {
    let proxy_ipc = proxy.clone();
    let proxy_title = proxy.clone();
    let proxy_nav = proxy.clone();
    let adblock_nav = Arc::clone(&adblock_on);

    let mut builder = WebViewBuilder::with_web_context(ctx)
        .with_bounds(bounds)
        .with_devtools(true)
        .with_initialization_script(adblock::KEYBIND_INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            let _ = proxy_ipc.send_event(UserEvent::Ipc(req.body().to_string()));
        })
        .with_document_title_changed_handler(move |title| {
            let _ = proxy_title.send_event(UserEvent::TitleChanged(id, title));
        })
        .with_navigation_handler(move |nav_url: String| {
            if adblock_nav.load(Ordering::Relaxed) && adblock::is_blocked_url(&nav_url) {
                blocked_count.fetch_add(1, Ordering::Relaxed);
                return false;
            }
            let _ = proxy_nav.send_event(UserEvent::UrlChanged(id, nav_url));
            true
        });

    if adblock_on.load(Ordering::Relaxed) {
        builder = builder.with_initialization_script(adblock::ADBLOCK_INIT_SCRIPT);
    }
    if url == "strix://newtab" {
        builder = builder.with_html(ui::NEWTAB_HTML);
    } else {
        builder = builder.with_url(url);
    }
    builder.build_as_child(window).expect("Failed to create tab WebView2")
}

fn spawn_tab_webview(
    window: &Window,
    contexts: &mut HashMap<String, WebContext>,
    base_containers_dir: &PathBuf,
    id: usize,
    container: &str,
    url: &str,
    bounds: Rect,
    proxy: EventLoopProxy<UserEvent>,
    adblock_on: Arc<AtomicBool>,
    blocked_count: Arc<AtomicUsize>,
) -> (WebView, Option<WebContext>, Option<PathBuf>) {
    if container == "burner" {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let bdir = std::env::var("TEMP")
            .map(PathBuf::from)
            .unwrap_or_else(|_| base_containers_dir.clone())
            .join(format!("strix-burner-{}-{}", id, ts));
        let _ = std::fs::create_dir_all(&bdir);
        let mut bctx = WebContext::new(Some(bdir.clone()));
        let wv = make_tab_webview(window, &mut bctx, id, url, bounds, proxy, adblock_on, blocked_count);
        return (wv, Some(bctx), Some(bdir));
    }

    let key = match container {
        "work" | "dev" => container.to_string(),
        _ => "personal".to_string(),
    };
    let ctx = contexts.entry(key.clone()).or_insert_with(|| {
        let dir = base_containers_dir.join(&key);
        let _ = std::fs::create_dir_all(&dir);
        WebContext::new(Some(dir))
    });
    let wv = make_tab_webview(window, ctx, id, url, bounds, proxy, adblock_on, blocked_count);
    (wv, None, None)
}

fn content_rect(_win_w: f64, win_h: f64, x: f64, w: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x, CHROME_HEIGHT).into(),
        size: WrySize::new(w.max(100.0), (win_h - CHROME_HEIGHT).max(100.0)).into(),
    }
}

fn save_session(persisted: &mut storage::PersistedState, tabs: &[Tab]) {
    persisted.saved_tabs = tabs
        .iter()
        .filter(|t| t.container != "burner")
        .map(|t| storage::SavedTab {
            url: t.url.clone(),
            title: t.title.clone(),
            container: t.container.clone(),
        })
        .collect();
    storage::save(persisted);
}

fn main() {
    wipe_stale_burners();
    let mut persisted = storage::load();

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("Strix Browser v2")
        .with_inner_size(LogicalSize::new(1520.0, 940.0))
        .with_theme(Some(Theme::Dark))
        .build(&event_loop)
        .expect("Failed to build window");

    let containers_dir = std::env::var("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("StrixBrowser").join("containers"))
        .unwrap_or_else(|_| PathBuf::from("strix-containers"));
    let _ = std::fs::create_dir_all(&containers_dir);
    let mut contexts: HashMap<String, WebContext> = HashMap::new();
    let mut chrome_ctx = {
        let d = containers_dir.join("_chrome");
        let _ = std::fs::create_dir_all(&d);
        WebContext::new(Some(d))
    };

    let init_size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let chrome_bounds = Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: WrySize::new(init_size.width, CHROME_HEIGHT).into(),
    };

    let proxy_chrome = proxy.clone();
    let chrome_wv = WebViewBuilder::with_web_context(&mut chrome_ctx)
        .with_bounds(chrome_bounds)
        .with_html(ui::CHROME_HTML)
        .with_ipc_handler(move |req| {
            let _ = proxy_chrome.send_event(UserEvent::Ipc(req.body().to_string()));
        })
        .build_as_child(&window)
        .expect("Failed to create chrome WebView2");

    let adblock_on = Arc::new(AtomicBool::new(true));
    let blocked_count = Arc::new(AtomicUsize::new(0));

    let cli_url = std::env::args().nth(1).map(|a| normalize_url(&a));
    let mut tabs: Vec<Tab> = Vec::new();
    let mut next_id: usize = 1;

    // Restore previous session tabs (sleeping except the first, so startup RAM stays tiny!)
    if cli_url.is_none() && !persisted.saved_tabs.is_empty() {
        for (idx, st) in persisted.saved_tabs.iter().take(12).enumerate() {
            let id = next_id;
            next_id += 1;
            let (wv, bctx, bdir) = if idx == 0 {
                let (w, c, d) = spawn_tab_webview(
                    &window,
                    &mut contexts,
                    &containers_dir,
                    id,
                    &st.container,
                    &st.url,
                    content_rect(init_size.width, init_size.height, 0.0, init_size.width),
                    proxy.clone(),
                    Arc::clone(&adblock_on),
                    Arc::clone(&blocked_count),
                );
                (Some(w), c, d)
            } else {
                (None, None, None) // Lazy-loaded sleeping tabs -> 0 MB RAM until clicked!
            };
            tabs.push(Tab {
                id,
                title: st.title.clone(),
                url: st.url.clone(),
                container: st.container.clone(),
                zoom: 1.0,
                webview: wv,
                burner_ctx: bctx,
                burner_dir: bdir,
                last_active: Instant::now(),
            });
        }
    }

    if tabs.is_empty() {
        let initial_url = cli_url.unwrap_or_else(|| "strix://newtab".into());
        let id = next_id;
        next_id += 1;
        let (wv, bctx, bdir) = spawn_tab_webview(
            &window,
            &mut contexts,
            &containers_dir,
            id,
            "personal",
            &initial_url,
            content_rect(init_size.width, init_size.height, 0.0, init_size.width),
            proxy.clone(),
            Arc::clone(&adblock_on),
            Arc::clone(&blocked_count),
        );
        tabs.push(Tab {
            id,
            title: if initial_url == "strix://newtab" { "New Tab".into() } else { initial_url.clone() },
            url: initial_url,
            container: "personal".into(),
            zoom: 1.0,
            webview: Some(wv),
            burner_ctx: bctx,
            burner_dir: bdir,
            last_active: Instant::now(),
        });
    }

    let mut active_id: usize = tabs[0].id;
    let mut secondary_id: usize = 0;
    let mut split_mode = false;
    let mut overlay_open = false;

    let proxy_bg = proxy.clone();
    thread::spawn(move || {
        let mut ticks: u64 = 0;
        loop {
            let t = telemetry::sample();
            let _ = proxy_bg.send_event(UserEvent::TelemetryTick(t));
            ticks += 1;
            if ticks % 10 == 0 {
                let _ = proxy_bg.send_event(UserEvent::SleepSweep);
            }
            thread::sleep(Duration::from_secs(3));
        }
    });

    let push_state = |chrome: &WebView,
                      tabs: &[Tab],
                      active_id: usize,
                      secondary_id: usize,
                      split: bool,
                      ab: &Arc<AtomicBool>,
                      bc: &Arc<AtomicUsize>,
                      persisted: &storage::PersistedState| {
        let active_url = tabs
            .iter()
            .find(|t| t.id == active_id)
            .map(|t| t.url.clone())
            .unwrap_or_default();
        let bookmarked = persisted.bookmarks.iter().any(|b| b.url == active_url);
        let dto = StateDto {
            tabs: tabs
                .iter()
                .map(|t| TabDto {
                    id: t.id,
                    title: if t.title.is_empty() { "Tab".into() } else { t.title.clone() },
                    url: t.url.clone(),
                    container: t.container.clone(),
                    sleeping: t.webview.is_none(),
                })
                .collect(),
            active_id,
            secondary_id,
            active_url,
            bookmarked,
            split,
            adblock: ab.load(Ordering::Relaxed),
            blocked_count: bc.load(Ordering::Relaxed),
        };
        if let Ok(js) = serde_json::to_string(&dto) {
            let _ = chrome.evaluate_script(&format!("window.__strixUpdateState({});", js));
        }
    };

    let layout_views = |window: &Window,
                        chrome: &WebView,
                        tabs: &mut [Tab],
                        active_id: usize,
                        secondary_id: usize,
                        split: bool,
                        overlay: bool| {
        let sz = window.inner_size().to_logical::<f64>(window.scale_factor());
        let ch_h = if overlay { sz.height } else { CHROME_HEIGHT };
        let _ = chrome.set_bounds(Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: WrySize::new(sz.width, ch_h).into(),
        });

        for t in tabs.iter_mut() {
            if let Some(wv) = &t.webview {
                if overlay {
                    let _ = wv.set_visible(false);
                } else if split && secondary_id != 0 && secondary_id != active_id {
                    if t.id == active_id {
                        let _ = wv.set_bounds(content_rect(sz.width, sz.height, 0.0, sz.width / 2.0 - 1.0));
                        let _ = wv.set_visible(true);
                    } else if t.id == secondary_id {
                        let _ = wv.set_bounds(content_rect(sz.width, sz.height, sz.width / 2.0 + 1.0, sz.width / 2.0 - 1.0));
                        let _ = wv.set_visible(true);
                    } else {
                        let _ = wv.set_visible(false);
                    }
                } else if t.id == active_id {
                    let _ = wv.set_bounds(content_rect(sz.width, sz.height, 0.0, sz.width));
                    let _ = wv.set_visible(true);
                } else {
                    let _ = wv.set_visible(false);
                }
            }
        }
    };

    push_state(&chrome_wv, &tabs, active_id, secondary_id, split_mode, &adblock_on, &blocked_count, &persisted);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                save_session(&mut persisted, &tabs);
                wipe_stale_burners();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                layout_views(&window, &chrome_wv, &mut tabs, active_id, secondary_id, split_mode, overlay_open);
            }
            Event::UserEvent(UserEvent::TelemetryTick(t)) => {
                if let Ok(js) = serde_json::to_string(&t) {
                    let _ = chrome_wv.evaluate_script(&format!("window.__strixUpdateTelemetry({});", js));
                }
                push_state(&chrome_wv, &tabs, active_id, secondary_id, split_mode, &adblock_on, &blocked_count, &persisted);
            }
            Event::UserEvent(UserEvent::SleepSweep) => {
                let now = Instant::now();
                let mut changed = false;
                for t in tabs.iter_mut() {
                    let visible = t.id == active_id || (split_mode && t.id == secondary_id);
                    if !visible && t.webview.is_some() && now.duration_since(t.last_active).as_secs() >= AUTO_SLEEP_SECS {
                        t.webview = None;
                        changed = true;
                    }
                }
                if changed {
                    push_state(&chrome_wv, &tabs, active_id, secondary_id, split_mode, &adblock_on, &blocked_count, &persisted);
                }
            }
            Event::UserEvent(UserEvent::TitleChanged(id, title)) => {
                if let Some(t) = tabs.iter_mut().find(|t| t.id == id) {
                    if !title.trim().is_empty() {
                        t.title = title;
                        if t.container != "burner" {
                            storage::record_history(&mut persisted, &t.title, &t.url);
                        }
                    }
                }
                push_state(&chrome_wv, &tabs, active_id, secondary_id, split_mode, &adblock_on, &blocked_count, &persisted);
            }
            Event::UserEvent(UserEvent::UrlChanged(id, url)) => {
                if let Some(t) = tabs.iter_mut().find(|t| t.id == id) {
                    t.url = url;
                    if t.container != "burner" {
                        storage::record_history(&mut persisted, &t.title, &t.url);
                    }
                }
                save_session(&mut persisted, &tabs);
                push_state(&chrome_wv, &tabs, active_id, secondary_id, split_mode, &adblock_on, &blocked_count, &persisted);
            }
            Event::UserEvent(UserEvent::BoxDeckReady(deck)) => {
                if let Ok(js) = serde_json::to_string(&deck) {
                    let _ = chrome_wv.evaluate_script(&format!("window.__strixBoxDeck({});", js));
                }
            }
            Event::UserEvent(UserEvent::BoxCmdOutput(out)) => {
                if let Ok(js) = serde_json::to_string(&out) {
                    let _ = chrome_wv.evaluate_script(&format!("window.__strixBoxOut({});", js));
                }
                let p = proxy.clone();
                thread::spawn(move || {
                    let _ = p.send_event(UserEvent::BoxDeckReady(box_bridge::fetch_deck()));
                });
            }
            Event::UserEvent(UserEvent::FccReady(res)) => match res {
                Ok(url) => {
                    let _ = proxy.send_event(UserEvent::Ipc(format!(
                        "{{\"type\":\"new_tab\",\"url\":\"{}\",\"container\":\"dev\"}}",
                        url
                    )));
                }
                Err(e) => {
                    let _ = chrome_wv.evaluate_script(&format!(
                        "window.__strixToast({});",
                        serde_json::to_string(&e).unwrap()
                    ));
                }
            },
            Event::UserEvent(UserEvent::Ipc(raw)) => {
                let Ok(msg) = serde_json::from_str::<IpcMsg>(&raw) else { return; };
                let sz = window.inner_size().to_logical::<f64>(window.scale_factor());

                match msg {
                    IpcMsg::Navigate { url } => {
                        let norm = normalize_url(&url);
                        if let Some(t) = tabs.iter_mut().find(|t| t.id == active_id) {
                            t.url = norm.clone();
                            t.last_active = Instant::now();
                            if t.webview.is_none() {
                                let (wv, bctx, bdir) = spawn_tab_webview(&window, &mut contexts, &containers_dir, t.id, &t.container, &norm, content_rect(sz.width, sz.height, 0.0, sz.width), proxy.clone(), Arc::clone(&adblock_on), Arc::clone(&blocked_count));
                                t.webview = Some(wv); t.burner_ctx = bctx; t.burner_dir = bdir;
                            } else if let Some(wv) = &t.webview {
                                if norm == "strix://newtab" { let _ = wv.load_html(ui::NEWTAB_HTML); }
                                else { let _ = wv.load_url(&norm); }
                            }
                        }
                        save_session(&mut persisted, &tabs);
                    }
                    IpcMsg::NewTab { url, container } => {
                        let id = next_id; next_id += 1;
                        let cont = container.unwrap_or_else(|| "personal".into());
                        let norm = normalize_url(&url);
                        let (wv, bctx, bdir) = spawn_tab_webview(&window, &mut contexts, &containers_dir, id, &cont, &norm, content_rect(sz.width, sz.height, 0.0, sz.width), proxy.clone(), Arc::clone(&adblock_on), Arc::clone(&blocked_count));
                        if split_mode && secondary_id == 0 { secondary_id = active_id; }
                        tabs.push(Tab {
                            id,
                            title: if norm == "strix://newtab" { "New Tab".into() } else { norm.clone() },
                            url: norm,
                            container: cont,
                            zoom: 1.0,
                            webview: Some(wv),
                            burner_ctx: bctx,
                            burner_dir: bdir,
                            last_active: Instant::now(),
                        });
                        active_id = id;
                        save_session(&mut persisted, &tabs);
                    }
                    IpcMsg::SwitchTab { id } => {
                        if tabs.iter().any(|t| t.id == id) {
                            if split_mode && id != active_id { secondary_id = active_id; }
                            active_id = id;
                            if let Some(t) = tabs.iter_mut().find(|t| t.id == active_id) {
                                t.last_active = Instant::now();
                                if t.webview.is_none() {
                                    let (wv, bctx, bdir) = spawn_tab_webview(&window, &mut contexts, &containers_dir, t.id, &t.container, &t.url, content_rect(sz.width, sz.height, 0.0, sz.width), proxy.clone(), Arc::clone(&adblock_on), Arc::clone(&blocked_count));
                                    t.webview = Some(wv); t.burner_ctx = bctx; t.burner_dir = bdir;
                                }
                            }
                        }
                    }
                    IpcMsg::CloseTab { id } => {
                        if tabs.len() <= 1 {
                            save_session(&mut persisted, &tabs);
                            wipe_stale_burners();
                            *control_flow = ControlFlow::Exit;
                            return;
                        }
                        let mut dir_to_wipe: Option<PathBuf> = None;
                        if let Some(pos) = tabs.iter().position(|t| t.id == id) {
                            let mut removed = tabs.remove(pos);
                            removed.webview = None;
                            removed.burner_ctx = None;
                            dir_to_wipe = removed.burner_dir.take();
                        }
                        if let Some(d) = dir_to_wipe {
                            thread::spawn(move || { thread::sleep(Duration::from_millis(400)); let _ = std::fs::remove_dir_all(d); });
                        }
                        if active_id == id { active_id = tabs.last().map(|t| t.id).unwrap_or(0); }
                        if secondary_id == id || secondary_id == active_id {
                            secondary_id = tabs.iter().find(|t| t.id != active_id).map(|t| t.id).unwrap_or(0);
                        }
                        if let Some(t) = tabs.iter_mut().find(|t| t.id == active_id) {
                            t.last_active = Instant::now();
                            if t.webview.is_none() {
                                let (wv, bctx, bdir) = spawn_tab_webview(&window, &mut contexts, &containers_dir, t.id, &t.container, &t.url, content_rect(sz.width, sz.height, 0.0, sz.width), proxy.clone(), Arc::clone(&adblock_on), Arc::clone(&blocked_count));
                                t.webview = Some(wv); t.burner_ctx = bctx; t.burner_dir = bdir;
                            }
                        }
                        save_session(&mut persisted, &tabs);
                    }
                    IpcMsg::CloseActive => {
                        let _ = proxy.send_event(UserEvent::Ipc(format!("{{\"type\":\"close_tab\",\"id\":{}}}", active_id)));
                        return;
                    }
                    IpcMsg::Back => {
                        if let Some(Some(wv)) = tabs.iter().find(|t| t.id == active_id).map(|t| &t.webview) { let _ = wv.evaluate_script("history.back();"); }
                    }
                    IpcMsg::Forward => {
                        if let Some(Some(wv)) = tabs.iter().find(|t| t.id == active_id).map(|t| &t.webview) { let _ = wv.evaluate_script("history.forward();"); }
                    }
                    IpcMsg::Reload => {
                        if let Some(Some(wv)) = tabs.iter().find(|t| t.id == active_id).map(|t| &t.webview) { let _ = wv.evaluate_script("location.reload();"); }
                    }
                    IpcMsg::ToggleSplit => {
                        split_mode = !split_mode;
                        if split_mode {
                            if let Some(other) = tabs.iter_mut().find(|t| t.id != active_id) {
                                secondary_id = other.id;
                                other.last_active = Instant::now();
                                if other.webview.is_none() {
                                    let (wv, bctx, bdir) = spawn_tab_webview(&window, &mut contexts, &containers_dir, other.id, &other.container, &other.url, content_rect(sz.width, sz.height, sz.width / 2.0, sz.width / 2.0), proxy.clone(), Arc::clone(&adblock_on), Arc::clone(&blocked_count));
                                    other.webview = Some(wv); other.burner_ctx = bctx; other.burner_dir = bdir;
                                }
                            } else {
                                let id = next_id; next_id += 1;
                                let (wv, bctx, bdir) = spawn_tab_webview(&window, &mut contexts, &containers_dir, id, "personal", "strix://newtab", content_rect(sz.width, sz.height, sz.width / 2.0, sz.width / 2.0), proxy.clone(), Arc::clone(&adblock_on), Arc::clone(&blocked_count));
                                tabs.push(Tab { id, title: "New Tab".into(), url: "strix://newtab".into(), container: "personal".into(), zoom: 1.0, webview: Some(wv), burner_ctx: bctx, burner_dir: bdir, last_active: Instant::now() });
                                secondary_id = id;
                            }
                        }
                    }
                    IpcMsg::SleepOthers => {
                        for t in tabs.iter_mut() {
                            let visible = t.id == active_id || (split_mode && t.id == secondary_id);
                            if !visible { t.webview = None; }
                        }
                    }
                    IpcMsg::ToggleAdblock => {
                        let cur = adblock_on.load(Ordering::Relaxed);
                        adblock_on.store(!cur, Ordering::Relaxed);
                    }
                    IpcMsg::ToggleBookmark => {
                        if let Some(t) = tabs.iter().find(|t| t.id == active_id) {
                            let added = storage::toggle_bookmark(&mut persisted, &t.title, &t.url);
                            let msg = if added { "Bookmarked ★" } else { "Removed bookmark" };
                            let _ = chrome_wv.evaluate_script(&format!("window.__strixToast({});", serde_json::to_string(msg).unwrap()));
                        }
                    }
                    IpcMsg::GetLibrary => {
                        if let Ok(js) = serde_json::to_string(&persisted) {
                            let _ = chrome_wv.evaluate_script(&format!("window.__strixLibrary({});", js));
                        }
                    }
                    IpcMsg::OverlayOpen => { overlay_open = true; }
                    IpcMsg::OverlayClose => { overlay_open = false; }
                    IpcMsg::FindInPage { query } => {
                        if let Some(Some(wv)) = tabs.iter().find(|t| t.id == active_id).map(|t| &t.webview) {
                            if let Ok(q) = serde_json::to_string(&query) {
                                let _ = wv.evaluate_script(&format!("window.find({});", q));
                            }
                        }
                    }
                    IpcMsg::Zoom { delta } => {
                        if let Some(t) = tabs.iter_mut().find(|t| t.id == active_id) {
                            t.zoom = if delta == 0.0 { 1.0 } else { (t.zoom + delta).clamp(0.5, 2.5) };
                            if let Some(wv) = &t.webview {
                                let _ = wv.zoom(t.zoom);
                            }
                        }
                    }
                    IpcMsg::BoxRefresh => {
                        let p = proxy.clone();
                        thread::spawn(move || {
                            let _ = p.send_event(UserEvent::BoxDeckReady(box_bridge::fetch_deck()));
                        });
                    }
                    IpcMsg::BoxRun { cmd } => {
                        let p = proxy.clone();
                        thread::spawn(move || {
                            let out = box_bridge::run_box_cmd(&cmd);
                            let _ = p.send_event(UserEvent::BoxCmdOutput(out));
                        });
                    }
                    IpcMsg::FccOpen => {
                        let p = proxy.clone();
                        thread::spawn(move || {
                            let _ = p.send_event(UserEvent::FccReady(box_bridge::ensure_fcc_running()));
                        });
                    }
                    IpcMsg::FccClaudeTerm => {
                        thread::spawn(|| {
                            let _ = box_bridge::ensure_fcc_running();
                            box_bridge::launch_fcc_claude_terminal();
                        });
                    }
                    IpcMsg::PluginClone => {
                        overlay_open = false;
                        if let Some(Some(wv)) = tabs.iter().find(|t| t.id == active_id).map(|t| &t.webview) {
                            let _ = wv.evaluate_script(plugins::PLUGIN_SITE_CLONE_JS);
                        }
                    }
                    IpcMsg::PluginCloneResult { host, html } => {
                        match plugins::save_site_clone(&host, &html) {
                            Ok(path) => {
                                let msg = format!("Site cloned -> {}", path.display());
                                let _ = chrome_wv.evaluate_script(&format!("window.__strixToast({});", serde_json::to_string(&msg).unwrap()));
                            }
                            Err(e) => {
                                let _ = chrome_wv.evaluate_script(&format!("window.__strixToast({});", serde_json::to_string(&e).unwrap()));
                            }
                        }
                    }
                    IpcMsg::PluginExtract => {
                        if let Some(Some(wv)) = tabs.iter().find(|t| t.id == active_id).map(|t| &t.webview) {
                            let _ = wv.evaluate_script(plugins::PLUGIN_EXTRACT_JS);
                        }
                    }
                    IpcMsg::PluginExtractResult { data } => {
                        overlay_open = true;
                        if let Ok(js) = serde_json::to_string(&data) {
                            let _ = chrome_wv.evaluate_script(&format!("window.__strixExtractResult({});", js));
                        }
                    }
                    IpcMsg::PluginReader => {
                        overlay_open = false;
                        if let Some(Some(wv)) = tabs.iter().find(|t| t.id == active_id).map(|t| &t.webview) {
                            let _ = wv.evaluate_script(plugins::PLUGIN_READER_TOGGLE_JS);
                        }
                    }
                    IpcMsg::PluginXray => {
                        overlay_open = false;
                        if let Some(Some(wv)) = tabs.iter().find(|t| t.id == active_id).map(|t| &t.webview) {
                            let _ = wv.evaluate_script(plugins::PLUGIN_XRAY_TOGGLE_JS);
                        }
                    }
                    IpcMsg::PluginToast { msg } => {
                        let _ = chrome_wv.evaluate_script(&format!("window.__strixToast({});", serde_json::to_string(&msg).unwrap()));
                    }
                    IpcMsg::Shortcut { key } => match key.as_str() {
                        "t" => { let _ = proxy.send_event(UserEvent::Ipc("{\"type\":\"new_tab\",\"url\":\"\",\"container\":\"personal\"}".into())); return; }
                        "w" => { let _ = proxy.send_event(UserEvent::Ipc(format!("{{\"type\":\"close_tab\",\"id\":{}}}", active_id))); return; }
                        "k" => { overlay_open = true; let _ = chrome_wv.evaluate_script("window.__strixOpenPalette('cmd');"); }
                        "f" => { overlay_open = true; let _ = chrome_wv.evaluate_script("window.__strixOpenPalette('find');"); }
                        "h" => { overlay_open = true; let _ = chrome_wv.evaluate_script("window.__strixOpenHistory();"); }
                        "l" => { let _ = chrome_wv.evaluate_script("window.__strixFocusOmnibox();"); }
                        "\\" => { let _ = proxy.send_event(UserEvent::Ipc("{\"type\":\"toggle_split\"}".into())); return; }
                        "r" => { let _ = proxy.send_event(UserEvent::Ipc("{\"type\":\"reload\"}".into())); return; }
                        "=" | "+" => { let _ = proxy.send_event(UserEvent::Ipc("{\"type\":\"zoom\",\"delta\":0.1}".into())); return; }
                        "-" => { let _ = proxy.send_event(UserEvent::Ipc("{\"type\":\"zoom\",\"delta\":-0.1}".into())); return; }
                        "0" => { let _ = proxy.send_event(UserEvent::Ipc("{\"type\":\"zoom\",\"delta\":0.0}".into())); return; }
                        "back" => { let _ = proxy.send_event(UserEvent::Ipc("{\"type\":\"back\"}".into())); return; }
                        "forward" => { let _ = proxy.send_event(UserEvent::Ipc("{\"type\":\"forward\"}".into())); return; }
                        _ => {}
                    },
                }

                layout_views(&window, &chrome_wv, &mut tabs, active_id, secondary_id, split_mode, overlay_open);
                push_state(&chrome_wv, &tabs, active_id, secondary_id, split_mode, &adblock_on, &blocked_count, &persisted);
            }
            _ => {}
        }
    });
}
