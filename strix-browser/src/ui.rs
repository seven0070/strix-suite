/// Strix Browser v2 Chrome UI — Container Tabs, Bookmarks, History, Find, Unified Box Deck & Built-in Dev Plugins
pub const CHROME_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<style>
  :root {
    --bg: #0b0d12;
    --surface: #131722;
    --surface-hover: #1b2233;
    --border: #232b3e;
    --text: #e6edf7;
    --muted: #7f8ca8;
    --accent: #38bdf8;
    --accent-dim: rgba(56,189,248,0.14);
    --green: #34d399;
    --amber: #fbbf24;
    --red: #f87171;
    --purple: #a78bfa;
  }
  * { box-sizing: border-box; margin: 0; padding: 0; user-select: none; }
  html, body {
    background: var(--bg);
    color: var(--text);
    font-family: 'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif;
    font-size: 13px;
    overflow: hidden;
    height: 100%;
  }
  .shell { display: flex; flex-direction: column; height: 88px; border-bottom: 1px solid var(--border); }
  .tabbar {
    display: flex; align-items: center; gap: 4px; height: 38px;
    padding: 4px 8px 0 8px; background: #080a0f; overflow-x: auto;
  }
  .tabbar::-webkit-scrollbar { display: none; }
  .brand { font-weight: 800; font-size: 11px; letter-spacing: 1.5px; color: var(--accent); padding: 0 10px 0 6px; white-space: nowrap; }
  .tab {
    display: flex; align-items: center; gap: 6px; max-width: 220px; min-width: 110px;
    height: 32px; padding: 0 9px; border-radius: 8px 8px 0 0;
    background: transparent; color: var(--muted); cursor: pointer;
    border: 1px solid transparent; border-top: 2px solid transparent; border-bottom: none;
    transition: background 0.12s;
  }
  .tab:hover { background: var(--surface); color: var(--text); }
  .tab.active { background: var(--surface); color: var(--text); border-color: var(--border); }
  .tab.c-personal { border-top-color: #38bdf8; }
  .tab.c-work     { border-top-color: #fbbf24; }
  .tab.c-dev      { border-top-color: #34d399; }
  .tab.c-burner   { border-top-color: #f87171; }
  .tab.secondary { box-shadow: inset 0 0 0 1px rgba(56,189,248,0.45); background: rgba(56,189,248,0.08); color: var(--text); }
  .tab.sleeping { opacity: 0.6; font-style: italic; }
  .tab-dot { width: 7px; height: 7px; border-radius: 50%; flex-shrink: 0; }
  .c-personal .tab-dot { background: #38bdf8; }
  .c-work .tab-dot     { background: #fbbf24; }
  .c-dev .tab-dot      { background: #34d399; }
  .c-burner .tab-dot   { background: #f87171; }
  .tab.sleeping .tab-dot { background: var(--muted); }
  .tab-tag { font-size: 9px; font-weight: 700; text-transform: uppercase; padding: 1px 4px; border-radius: 4px; flex-shrink: 0; }
  .c-work .tab-tag   { background: rgba(251,191,36,0.16); color: #fbbf24; }
  .c-dev .tab-tag    { background: rgba(52,211,153,0.16); color: #34d399; }
  .c-burner .tab-tag { background: rgba(248,113,113,0.18); color: #f87171; }
  .tab-title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1; font-size: 12px; }
  .tab-close { width: 16px; height: 16px; border-radius: 4px; display: grid; place-items: center; font-size: 12px; color: var(--muted); flex-shrink: 0; }
  .tab-close:hover { background: rgba(248,113,113,0.2); color: var(--red); }
  .btn-new { width: 26px; height: 26px; border-radius: 6px; border: none; background: transparent; color: var(--muted); font-size: 17px; cursor: pointer; display: grid; place-items: center; flex-shrink: 0; }
  .btn-new:hover { background: var(--surface-hover); color: var(--text); }
  .c-bar { display: inline-flex; align-items: center; gap: 3px; margin-left: 4px; flex-shrink: 0; }
  .c-chip { height: 22px; padding: 0 7px; border-radius: 5px; border: 1px solid var(--border); background: var(--surface); font-size: 10px; font-weight: 600; cursor: pointer; }
  .c-chip:hover { filter: brightness(1.25); }
  .c-chip.work   { color: #fbbf24; border-color: rgba(251,191,36,0.35); }
  .c-chip.dev    { color: #34d399; border-color: rgba(52,211,153,0.35); }
  .c-chip.burner { color: #f87171; border-color: rgba(248,113,113,0.4); }

  .toolbar { display: flex; align-items: center; gap: 5px; height: 49px; padding: 0 10px; background: var(--surface); }
  .icon-btn {
    height: 30px; min-width: 28px; padding: 0 8px; border-radius: 7px;
    border: 1px solid transparent; background: transparent; color: var(--muted);
    cursor: pointer; font-size: 12px; display: inline-flex; align-items: center; gap: 4px; white-space: nowrap;
  }
  .icon-btn:hover { background: var(--surface-hover); color: var(--text); }
  .icon-btn.on { background: var(--accent-dim); color: var(--accent); border-color: rgba(56,189,248,0.35); }
  .icon-btn.star-on { color: var(--amber); }
  .icon-btn.dev-btn { color: var(--purple); }
  .icon-btn.box-btn { color: var(--green); }
  .omnibox {
    flex: 1; height: 32px; background: var(--bg); border: 1px solid var(--border);
    border-radius: 8px; padding: 0 12px; color: var(--text); font-size: 13px; outline: none; user-select: text;
  }
  .omnibox:focus { border-color: var(--accent); box-shadow: 0 0 0 2px rgba(56,189,248,0.18); }

  .pill {
    display: inline-flex; align-items: center; gap: 8px; height: 28px; padding: 0 10px;
    border-radius: 999px; background: var(--bg); border: 1px solid var(--border);
    font-size: 11px; color: var(--muted); white-space: nowrap; font-variant-numeric: tabular-nums;
  }
  .pill b { color: var(--text); font-weight: 600; }
  .ram-ok { color: var(--green) !important; }
  .ram-warn { color: var(--amber) !important; }
  .ram-high { color: var(--red) !important; }

  /* Overlays (Palette / Box Deck / Dev Plugins / History / Find) */
  .overlay {
    display: none; position: fixed; inset: 88px 0 0 0; background: rgba(6,8,12,0.78);
    backdrop-filter: blur(8px); align-items: flex-start; justify-content: center; padding: 28px 20px; overflow-y: auto;
  }
  .overlay.open { display: flex; }
  .modal {
    width: 780px; max-width: 94vw; max-height: calc(100vh - 140px); display: flex; flex-direction: column;
    background: var(--surface); border: 1px solid var(--border); border-radius: 14px;
    box-shadow: 0 24px 64px rgba(0,0,0,0.7); overflow: hidden;
  }
  .modal-hdr {
    display: flex; align-items: center; justify-content: space-between;
    padding: 12px 16px; border-bottom: 1px solid var(--border); background: #0e121b;
  }
  .modal-hdr h3 { font-size: 14px; font-weight: 700; letter-spacing: 0.4px; }
  .modal-body { padding: 14px 16px; overflow-y: auto; display: flex; flex-direction: column; gap: 14px; user-select: text; }
  .input-row { display: flex; gap: 8px; }
  .input-row input {
    flex: 1; height: 34px; background: var(--bg); border: 1px solid var(--border);
    border-radius: 8px; padding: 0 12px; color: var(--text); font-size: 13px; outline: none; user-select: text;
  }
  .btn {
    height: 32px; padding: 0 12px; border-radius: 7px; border: 1px solid var(--border);
    background: var(--surface-hover); color: var(--text); cursor: pointer; font-size: 12px; font-weight: 600;
  }
  .btn:hover { border-color: var(--accent); color: var(--accent); }
  .btn.primary { background: var(--accent-dim); border-color: rgba(56,189,248,0.45); color: var(--accent); }
  .btn.danger { border-color: rgba(248,113,113,0.4); color: var(--red); }
  .sec-title { font-size: 11px; text-transform: uppercase; letter-spacing: 1px; color: var(--muted); margin-bottom: 6px; }
  .list-item {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: 8px 10px; border-radius: 8px; background: var(--bg); border: 1px solid var(--border);
    margin-bottom: 5px; font-size: 12px;
  }
  .list-item .sub { color: var(--muted); font-size: 11px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 460px; }
  .code-out {
    background: #07090d; border: 1px solid var(--border); border-radius: 8px; padding: 10px;
    font-family: Consolas, monospace; font-size: 12px; color: #cbd5e1; white-space: pre-wrap; max-height: 220px; overflow-y: auto;
  }
  .tabs-mini { display: flex; gap: 6px; flex-wrap: wrap; }
  .swatch-row { display: flex; gap: 6px; flex-wrap: wrap; }
  .swatch { display: inline-flex; align-items: center; gap: 5px; padding: 3px 8px; border-radius: 6px; background: var(--bg); border: 1px solid var(--border); font-size: 11px; }
  .swatch i { width: 12px; height: 12px; border-radius: 3px; display: inline-block; border: 1px solid rgba(255,255,255,0.2); }
  .toast {
    position: fixed; bottom: 16px; right: 16px; background: #111827; border: 1px solid var(--accent);
    color: var(--text); padding: 10px 14px; border-radius: 10px; font-size: 12px; display: none; z-index: 99;
    box-shadow: 0 10px 30px rgba(0,0,0,0.5); max-width: 520px; word-break: break-all;
  }
</style>
</head>
<body>
<div class="shell">
  <div class="tabbar">
    <div class="brand">STRIX</div>
    <div id="tabs" style="display:flex;gap:4px;align-items:center;"></div>
    <button class="btn-new" id="btnNew" title="New Personal Tab (Ctrl+T)">+</button>
    <div class="c-bar">
      <button class="c-chip work" id="btnWork" title="New Work Container Tab">+Work</button>
      <button class="c-chip dev" id="btnDev" title="New Dev Container Tab">+Dev</button>
      <button class="c-chip burner" id="btnBurner" title="New Burner Tab (Auto-Wipe)">+Burner</button>
    </div>
  </div>
  <div class="toolbar">
    <button class="icon-btn" id="btnBack" title="Back (Alt+Left)">&#8592;</button>
    <button class="icon-btn" id="btnFwd" title="Forward (Alt+Right)">&#8594;</button>
    <button class="icon-btn" id="btnReload" title="Reload (Ctrl+R)">&#8635;</button>
    <input class="omnibox" id="omnibox" placeholder="Search or enter URL (Ctrl+K Palette · Ctrl+F Find · Ctrl+H History)..." />
    <button class="icon-btn" id="btnStar" title="Bookmark this page">&#9734;</button>
    <button class="icon-btn" id="btnHist" title="Bookmarks & History (Ctrl+H)">&#9776;</button>
    <button class="icon-btn" id="btnSplit" title="Split View (Ctrl+\)">&#9703; Split</button>
    <button class="icon-btn" id="btnSleep" title="Sleep inactive tabs">&#9790;</button>
    <button class="icon-btn box-btn" id="btnBox" title="Unified strix-box & Localhost Deck">&#9889; Box</button>
    <button class="icon-btn" id="btnFcc" style="color:#f472b6;" title="Start & Open Free Claude Code (FCC :8082)">&#129302; FCC</button>
    <button class="icon-btn dev-btn" id="btnDevPlugins" title="Built-in Developer Plugins (Site Clone, Sorter, X-Ray, Reader)">&#129513; Dev</button>
    <button class="icon-btn on" id="btnShield" title="Ad & Tracker Blocker">&#9737; <span id="blockedCount">0</span></button>
    <div class="pill" title="Live ROG Strix G16 Telemetry">
      <span>RAM <b id="ramVal">--%</b></span>
      <span>RTX <b id="gpuVal">--°C</b></span>
    </div>
  </div>
</div>

<!-- Command Palette / Find Overlay -->
<div class="overlay" id="ovPalette">
  <div class="modal" style="width:620px;">
    <div class="modal-hdr">
      <h3 id="paletteTitle">Command Palette</h3>
      <button class="btn" onclick="closeOverlays()">Esc</button>
    </div>
    <div class="modal-body">
      <div class="input-row">
        <input id="paletteInput" placeholder="Type URL, search, or command..." />
      </div>
      <div id="paletteList"></div>
    </div>
  </div>
</div>

<!-- Unified Box & Localhost Deck -->
<div class="overlay" id="ovBox">
  <div class="modal">
    <div class="modal-hdr">
      <h3>&#9889; Strix Box &amp; Localhost Deck</h3>
      <div style="display:flex;gap:6px;">
        <button class="btn primary" onclick="closeOverlays();post({type:'fcc_open'})">&#129302; FCC UI</button>
        <button class="btn" onclick="post({type:'fcc_claude_term'})">Launch fcc-claude</button>
        <button class="btn" onclick="post({type:'box_refresh'})">Refresh</button>
        <button class="btn" onclick="closeOverlays()">Close</button>
      </div>
    </div>
    <div class="modal-body">
      <div>
        <div class="sec-title">Run strix-box Command (Daemonless OCI Engine)</div>
        <div class="input-row">
          <input id="boxCmdInput" placeholder="e.g. bench alpine 5 | images | pull python:3.12-alpine | run alpine uname -a" />
          <button class="btn primary" id="btnBoxRun">Run</button>
        </div>
        <div id="boxCmdOut" class="code-out" style="display:none;margin-top:8px;"></div>
      </div>
      <div>
        <div class="sec-title">Live Localhost Dev Ports (1-Click Open in Dev Container)</div>
        <div id="boxPorts">Loading...</div>
      </div>
      <div>
        <div class="sec-title">Cached OCI Images (strix-box)</div>
        <div id="boxImages">Loading...</div>
      </div>
      <div>
        <div class="sec-title">Active Containers</div>
        <div id="boxContainers">Loading...</div>
      </div>
    </div>
  </div>
</div>

<!-- Built-in Developer Plugins Drawer -->
<div class="overlay" id="ovDev">
  <div class="modal">
    <div class="modal-hdr">
      <h3>&#129513; Strix Dev Plugins — Clone · Sort · X-Ray · Reader</h3>
      <button class="btn" onclick="closeOverlays()">Close</button>
    </div>
    <div class="modal-body">
      <div class="tabs-mini">
        <button class="btn primary" onclick="post({type:'plugin_clone'})">&#128190; Site Clone (Save Local HTML)</button>
        <button class="btn primary" onclick="post({type:'plugin_extract'})">&#128269; Extract &amp; Sort Page Assets</button>
        <button class="btn" onclick="post({type:'plugin_xray'})">&#9638; Toggle CSS X-Ray</button>
        <button class="btn" onclick="post({type:'plugin_reader'})">&#128214; Toggle Reader Mode</button>
        <button class="btn" onclick="post({type:'zoom', delta: 0.1})">Zoom +</button>
        <button class="btn" onclick="post({type:'zoom', delta: -0.1})">Zoom -</button>
        <button class="btn" onclick="post({type:'zoom', delta: 0.0})">100%</button>
      </div>
      <div id="devOutput">
        <div style="color:var(--muted);font-size:12px;">Click <b>Site Clone</b> to export a standalone local HTML snapshot, or <b>Extract &amp; Sort Page Assets</b> to inspect and sort all Links, Images, Scripts, Styles, Colors, Fonts, and SEO stats from the active tab.</div>
      </div>
    </div>
  </div>
</div>

<!-- Bookmarks & History Overlay -->
<div class="overlay" id="ovHist">
  <div class="modal">
    <div class="modal-hdr">
      <h3>&#9733; Bookmarks &amp; History</h3>
      <button class="btn" onclick="closeOverlays()">Close</button>
    </div>
    <div class="modal-body">
      <div>
        <div class="sec-title">Bookmarks</div>
        <div id="bmList"></div>
      </div>
      <div>
        <div class="sec-title">Recent History (Burner tabs never recorded)</div>
        <div id="histList"></div>
      </div>
    </div>
  </div>
</div>

<div class="toast" id="toast"></div>

<script>
const post = (obj) => window.ipc.postMessage(JSON.stringify(obj));
const omnibox = document.getElementById('omnibox');
const paletteInput = document.getElementById('paletteInput');
const paletteList = document.getElementById('paletteList');
let paletteMode = 'cmd'; // 'cmd' or 'find'
let lastExtract = null;

function showToast(msg) {
  const el = document.getElementById('toast');
  el.textContent = msg;
  el.style.display = 'block';
  clearTimeout(el._t);
  el._t = setTimeout(() => { el.style.display = 'none'; }, 4500);
}

function openOverlay(id) {
  document.querySelectorAll('.overlay').forEach(o => o.classList.remove('open'));
  document.getElementById(id).classList.add('open');
  post({ type: 'overlay_open' });
}
function closeOverlays() {
  document.querySelectorAll('.overlay').forEach(o => o.classList.remove('open'));
  post({ type: 'overlay_close' });
}
document.querySelectorAll('.overlay').forEach(ov => {
  ov.onclick = (e) => { if (e.target === ov) closeOverlays(); };
});

const QUICK_CMDS = [
  { label: 'Free Claude Code (Start & Open FCC UI :8082)', hint: 'AI Harness', action: () => post({ type: 'fcc_open' }) },
  { label: 'Launch fcc-claude Terminal', hint: 'Free Claude Code CLI', action: () => post({ type: 'fcc_claude_term' }) },
  { label: 'Site Clone (Export Local HTML Snapshot)', hint: 'Dev Plugin', action: () => post({ type: 'plugin_clone' }) },
  { label: 'Extract & Sort Page Assets (Links/Imgs/Colors)', hint: 'Dev Plugin', action: () => { openOverlay('ovDev'); post({ type: 'plugin_extract' }); } },
  { label: 'Open Strix Box & Localhost Deck', hint: 'Container Engine', action: () => { openOverlay('ovBox'); post({ type: 'box_refresh' }); } },
  { label: 'New Work Container Tab', hint: 'Isolated Work session', action: () => post({ type: 'new_tab', url: '', container: 'work' }) },
  { label: 'New Dev Container Tab', hint: 'Isolated Dev session', action: () => post({ type: 'new_tab', url: '', container: 'dev' }) },
  { label: 'New Burner Tab (Auto-Wipe)', hint: 'Zero-trace container', action: () => post({ type: 'new_tab', url: '', container: 'burner' }) },
  { label: 'Toggle Reader Mode', hint: 'Focus reading', action: () => post({ type: 'plugin_reader' }) },
  { label: 'Toggle CSS Wireframe X-Ray', hint: 'Layout debug', action: () => post({ type: 'plugin_xray' }) },
  { label: 'Toggle Split View', hint: 'Ctrl+\\', action: () => post({ type: 'toggle_split' }) },
  { label: 'Sleep Background Tabs (Free RAM)', hint: 'Memory Guard', action: () => post({ type: 'sleep_others' }) },
];

function renderPalette(q) {
  if (paletteMode === 'find') {
    paletteList.innerHTML = '<div style="color:var(--muted);font-size:12px;">Press Enter to find text in the active tab.</div>';
    return;
  }
  const s = (q || '').trim().toLowerCase();
  const items = QUICK_CMDS.filter(c => !s || c.label.toLowerCase().includes(s) || c.hint.toLowerCase().includes(s));
  paletteList.innerHTML = '';
  items.forEach(it => {
    const el = document.createElement('div');
    el.className = 'list-item';
    el.style.cursor = 'pointer';
    el.innerHTML = `<span>${it.label}</span><span class="sub">${it.hint}</span>`;
    el.onclick = () => { closeOverlays(); it.action(); };
    paletteList.appendChild(el);
  });
}

paletteInput.oninput = () => renderPalette(paletteInput.value);
paletteInput.onkeydown = (e) => {
  if (e.key === 'Escape') closeOverlays();
  else if (e.key === 'Enter') {
    const v = paletteInput.value.trim();
    if (paletteMode === 'find') {
      closeOverlays();
      if (v) post({ type: 'find_in_page', query: v });
    } else {
      closeOverlays();
      if (v) post({ type: 'navigate', url: v });
    }
  }
};

omnibox.onkeydown = (e) => {
  if (e.key === 'Enter') {
    const v = omnibox.value.trim();
    if (v) post({ type: 'navigate', url: v });
    omnibox.blur();
  }
};
omnibox.onfocus = () => omnibox.select();

document.getElementById('btnNew').onclick = () => post({ type: 'new_tab', url: '', container: 'personal' });
document.getElementById('btnWork').onclick = () => post({ type: 'new_tab', url: '', container: 'work' });
document.getElementById('btnDev').onclick = () => post({ type: 'new_tab', url: '', container: 'dev' });
document.getElementById('btnBurner').onclick = () => post({ type: 'new_tab', url: '', container: 'burner' });
document.getElementById('btnBack').onclick = () => post({ type: 'back' });
document.getElementById('btnFwd').onclick = () => post({ type: 'forward' });
document.getElementById('btnReload').onclick = () => post({ type: 'reload' });
document.getElementById('btnStar').onclick = () => post({ type: 'toggle_bookmark' });
document.getElementById('btnSplit').onclick = () => post({ type: 'toggle_split' });
document.getElementById('btnSleep').onclick = () => post({ type: 'sleep_others' });
document.getElementById('btnShield').onclick = () => post({ type: 'toggle_adblock' });
document.getElementById('btnBox').onclick = () => { openOverlay('ovBox'); post({ type: 'box_refresh' }); };
document.getElementById('btnFcc').onclick = () => { showToast('Starting Free Claude Code (:8082)...'); post({ type: 'fcc_open' }); };
document.getElementById('btnDevPlugins').onclick = () => openOverlay('ovDev');
document.getElementById('btnHist').onclick = () => { openOverlay('ovHist'); post({ type: 'get_library' }); };

document.getElementById('btnBoxRun').onclick = () => {
  const cmd = document.getElementById('boxCmdInput').value.trim();
  if (!cmd) return;
  const out = document.getElementById('boxCmdOut');
  out.style.display = 'block';
  out.textContent = 'Running strix-box ' + cmd + '...';
  post({ type: 'box_run', cmd });
};
document.getElementById('boxCmdInput').onkeydown = (e) => {
  if (e.key === 'Enter') document.getElementById('btnBoxRun').click();
};

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') { closeOverlays(); return; }
  if (e.ctrlKey && e.key.toLowerCase() === 'k') { e.preventDefault(); window.__strixOpenPalette('cmd'); }
  else if (e.ctrlKey && e.key.toLowerCase() === 'f') { e.preventDefault(); window.__strixOpenPalette('find'); }
  else if (e.ctrlKey && e.key.toLowerCase() === 'h') { e.preventDefault(); openOverlay('ovHist'); post({ type: 'get_library' }); }
  else if (e.ctrlKey && e.key.toLowerCase() === 'l') { e.preventDefault(); omnibox.focus(); }
  else if (e.ctrlKey && e.key.toLowerCase() === 't') { e.preventDefault(); post({ type: 'new_tab', url: '', container: 'personal' }); }
  else if (e.ctrlKey && e.key.toLowerCase() === 'w') { e.preventDefault(); post({ type: 'close_active' }); }
  else if (e.ctrlKey && e.key === '\\') { e.preventDefault(); post({ type: 'toggle_split' }); }
});

window.__strixOpenPalette = (mode) => {
  paletteMode = mode || 'cmd';
  document.getElementById('paletteTitle').textContent = paletteMode === 'find' ? 'Find in Page (Ctrl+F)' : 'Command Palette (Ctrl+K)';
  paletteInput.placeholder = paletteMode === 'find' ? 'Type text to find on page...' : 'Type URL, search, or command...';
  openOverlay('ovPalette');
  paletteInput.value = '';
  renderPalette('');
  setTimeout(() => paletteInput.focus(), 10);
};
window.__strixFocusOmnibox = () => omnibox.focus();
window.__strixOpenHistory = () => { openOverlay('ovHist'); post({ type: 'get_library' }); };
window.__strixToast = (m) => showToast(m);

window.__strixUpdateState = (state) => {
  const tabsEl = document.getElementById('tabs');
  tabsEl.innerHTML = '';
  state.tabs.forEach(t => {
    const c = t.container || 'personal';
    const el = document.createElement('div');
    el.className = 'tab c-' + c
      + (t.id === state.active_id ? ' active' : '')
      + (state.split && t.id === state.secondary_id ? ' secondary' : '')
      + (t.sleeping ? ' sleeping' : '');
    el.title = `[${c.toUpperCase()}] ${t.url}` + (t.sleeping ? ' (Sleeping — 0 MB RAM)' : '');
    const badge = c === 'personal' ? '' : `<span class="tab-tag">${c === 'burner' ? '🔥' : c}</span>`;
    el.innerHTML = `<span class="tab-dot"></span>${badge}<span class="tab-title">${t.sleeping ? '💤 ' : ''}${t.title}</span><span class="tab-close">×</span>`;
    el.onclick = (e) => {
      if (e.target.classList.contains('tab-close')) post({ type: 'close_tab', id: t.id });
      else post({ type: 'switch_tab', id: t.id });
    };
    tabsEl.appendChild(el);
  });
  if (document.activeElement !== omnibox) {
    omnibox.value = state.active_url === 'strix://newtab' ? '' : state.active_url;
  }
  const star = document.getElementById('btnStar');
  star.innerHTML = state.bookmarked ? '&#9733;' : '&#9734;';
  star.classList.toggle('star-on', !!state.bookmarked);
  document.getElementById('btnSplit').classList.toggle('on', !!state.split);
  document.getElementById('btnShield').classList.toggle('on', !!state.adblock);
  document.getElementById('blockedCount').textContent = state.blocked_count;
};

window.__strixUpdateTelemetry = (t) => {
  const r = document.getElementById('ramVal');
  r.textContent = `${t.ram_pct}% (${t.ram_used_gb}G)`;
  r.className = t.ram_pct >= 85 ? 'ram-high' : (t.ram_pct >= 68 ? 'ram-warn' : 'ram-ok');
  document.getElementById('gpuVal').textContent = `${t.gpu_temp}`;
};

window.__strixBoxDeck = (d) => {
  const pEl = document.getElementById('boxPorts');
  pEl.innerHTML = d.ports.length ? d.ports.map(p =>
    `<div class="list-item"><span><b>:${p.port}</b> <span class="sub">(${p.process})</span></span><button class="btn primary" onclick="closeOverlays();post({type:'new_tab',url:'http://localhost:${p.port}',container:'dev'})">Open in Dev Tab</button></div>`
  ).join('') : '<div class="sub">No active dev localhost ports detected.</div>';

  const iEl = document.getElementById('boxImages');
  iEl.innerHTML = d.images.length ? d.images.map(im =>
    `<div class="list-item"><span><b>${im.image}</b> <span class="sub">${im.layers} layers · ${im.mb} MB</span></span><button class="btn" onclick="document.getElementById('boxCmdInput').value='bench ${im.image} 5';document.getElementById('btnBoxRun').click()">Bench</button></div>`
  ).join('') : '<div class="sub">No images cached yet. Run: pull alpine</div>';

  const cEl = document.getElementById('boxContainers');
  cEl.innerHTML = d.containers.length ? d.containers.map(c =>
    `<div class="list-item"><span><b>${c.id}</b> <span class="sub">${c.image} · ${c.status} (PID ${c.pid})</span></span><div style="display:flex;gap:5px;"><button class="btn" onclick="document.getElementById('boxCmdInput').value='logs ${c.id}';document.getElementById('btnBoxRun').click()">Logs</button><button class="btn danger" onclick="document.getElementById('boxCmdInput').value='rm ${c.id}';document.getElementById('btnBoxRun').click()">Stop/Rm</button></div></div>`
  ).join('') : '<div class="sub">No active containers (0.0 MB idle RAM).</div>';
};

window.__strixBoxOut = (txt) => {
  const out = document.getElementById('boxCmdOut');
  out.style.display = 'block';
  out.textContent = txt;
};

window.__strixLibrary = (lib) => {
  const bEl = document.getElementById('bmList');
  bEl.innerHTML = lib.bookmarks.length ? lib.bookmarks.map(b =>
    `<div class="list-item" style="cursor:pointer;" onclick="closeOverlays();post({type:'navigate',url:'${b.url.replace(/'/g,"\\'")}'})"><span><b>${b.title}</b><div class="sub">${b.url}</div></span></div>`
  ).join('') : '<div class="sub">No bookmarks yet — click ☆ in the toolbar.</div>';

  const hEl = document.getElementById('histList');
  hEl.innerHTML = lib.history.length ? lib.history.slice(0, 40).map(h =>
    `<div class="list-item" style="cursor:pointer;" onclick="closeOverlays();post({type:'navigate',url:'${h.url.replace(/'/g,"\\'")}'})"><span><b>${h.title}</b><div class="sub">${h.url}</div></span></div>`
  ).join('') : '<div class="sub">No browsing history yet.</div>';
};

window.__strixExtractResult = (data) => {
  lastExtract = data;
  openOverlay('ovDev');
  renderExtractTab('summary');
};

function renderExtractTab(kind) {
  if (!lastExtract) return;
  const d = lastExtract;
  const nav = `<div class="tabs-mini" style="margin-bottom:10px;">
    <button class="btn ${kind==='summary'?'primary':''}" onclick="renderExtractTab('summary')">Summary &amp; Design</button>
    <button class="btn ${kind==='links'?'primary':''}" onclick="renderExtractTab('links')">Links (${d.links.length})</button>
    <button class="btn ${kind==='images'?'primary':''}" onclick="renderExtractTab('images')">Images (${d.images.length})</button>
    <button class="btn ${kind==='scripts'?'primary':''}" onclick="renderExtractTab('scripts')">Scripts (${d.scripts.length})</button>
    <button class="btn ${kind==='headings'?'primary':''}" onclick="renderExtractTab('headings')">Headings (${d.headings.length})</button>
  </div>`;
  let body = '';
  if (kind === 'summary') {
    body = `<div class="list-item"><span><b>${d.title}</b><div class="sub">${d.url}</div></span><span class="sub">${d.dom_nodes} DOM nodes</span></div>`
      + (d.description ? `<div class="list-item"><span class="sub">SEO: ${d.description}</span></div>` : '')
      + `<div class="sec-title" style="margin-top:8px;">Detected Fonts</div><div class="swatch-row">${d.fonts.map(f=>`<span class="swatch">${f}</span>`).join('')}</div>`
      + `<div class="sec-title" style="margin-top:8px;">Computed Color Palette</div><div class="swatch-row">${d.colors.map(c=>`<span class="swatch"><i style="background:${c}"></i>${c}</span>`).join('')}</div>`;
  } else {
    const arr = d[kind] || [];
    body = `<div class="code-out">${arr.length ? arr.join('\n') : '(none)'}</div>`;
  }
  document.getElementById('devOutput').innerHTML = nav + body;
}
</script>
</body>
</html>
"##;

pub const NEWTAB_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>Strix New Tab</title>
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body {
    background: radial-gradient(ellipse at top, #11192c 0%, #090b10 65%);
    color: #e6edf7; font-family: 'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif;
    min-height: 100vh; display: flex; flex-direction: column; align-items: center;
    justify-content: center; padding: 32px;
  }
  .logo { font-size: 38px; font-weight: 800; letter-spacing: 5px; color: #38bdf8; margin-bottom: 6px; }
  .sub { font-size: 11px; color: #7f8ca8; letter-spacing: 1.4px; margin-bottom: 28px; }
  .search-wrap { width: 580px; max-width: 92vw; margin-bottom: 30px; }
  .search {
    width: 100%; height: 48px; border-radius: 12px; border: 1px solid #232b3e;
    background: #111622; color: #e6edf7; font-size: 15px; padding: 0 18px; outline: none;
  }
  .search:focus { border-color: #38bdf8; box-shadow: 0 0 0 3px rgba(56,189,248,0.16); }
  .grid { display: grid; grid-template-columns: repeat(4, 132px); gap: 12px; }
  .card {
    background: rgba(19,23,34,0.85); border: 1px solid #232b3e; border-radius: 12px;
    padding: 16px 12px; text-align: center; text-decoration: none; color: #e6edf7;
    transition: transform 0.12s, border-color 0.12s;
  }
  .card:hover { transform: translateY(-2px); border-color: #38bdf8; }
  .card .k { font-size: 13px; font-weight: 600; margin-bottom: 4px; }
  .card .u { font-size: 11px; color: #7f8ca8; }
  .tips { margin-top: 32px; font-size: 11px; color: #64748b; display: flex; gap: 16px; flex-wrap: wrap; justify-content: center; }
  kbd { background: #161d2e; border: 1px solid #27324a; border-radius: 4px; padding: 2px 6px; color: #cbd5e1; }
</style>
</head>
<body>
  <div class="logo">STRIX v2</div>
  <div class="sub">CONTAINERS · STRIX-BOX DECK · SITE CLONE · ASSET SORTER · 240Hz</div>
  <form class="search-wrap" onsubmit="event.preventDefault(); const v=document.getElementById('q').value.trim(); if(v){ location.href = v.includes('.') && !v.includes(' ') ? (v.startsWith('http')?v:'https://'+v) : 'https://duckduckgo.com/?q='+encodeURIComponent(v); }">
    <input class="search" id="q" placeholder="Search DuckDuckGo or enter any URL..." autofocus />
  </form>
  <div class="grid">
    <a class="card" href="https://github.com"><div class="k">GitHub</div><div class="u">github.com</div></a>
    <a class="card" href="https://www.youtube.com"><div class="k">YouTube</div><div class="u">youtube.com</div></a>
    <a class="card" href="https://news.ycombinator.com"><div class="k">Hacker News</div><div class="u">ycombinator</div></a>
    <a class="card" href="http://localhost:3000"><div class="k">Localhost</div><div class="u">:3000</div></a>
  </div>
  <div class="tips">
    <span><kbd>Ctrl+K</kbd> Palette</span>
    <span><kbd>Ctrl+F</kbd> Find</span>
    <span><kbd>Ctrl+H</kbd> History</span>
    <span><kbd>Ctrl+\</kbd> Split View</span>
    <span><kbd>⚡ Box</kbd> Containers</span>
    <span><kbd>🧩 Dev</kbd> Clone &amp; Sort</span>
  </div>
</body>
</html>
"##;
