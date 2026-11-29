use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Captures a standalone local HTML clone of the active page (rewriting relative URLs with <base>)
/// and posts it back to Rust to save under scratch/strix-clones/.
pub const PLUGIN_SITE_CLONE_JS: &str = r#"
(function() {
  try {
    const doc = document.documentElement.cloneNode(true);
    const head = doc.querySelector('head') || doc.insertBefore(document.createElement('head'), doc.firstChild);
    if (!head.querySelector('base')) {
      const base = document.createElement('base');
      base.href = location.href;
      head.insertBefore(base, head.firstChild);
    }
    // Strip our injected helper styles/scripts if any
    doc.querySelectorAll('#__strix_xray, #__strix_reader').forEach(el => el.remove());
    const html = '<!DOCTYPE html>\n' + doc.outerHTML;
    window.ipc && window.ipc.postMessage(JSON.stringify({
      type: 'plugin_clone_result',
      host: location.hostname || 'local',
      title: document.title || 'snapshot',
      html: html
    }));
  } catch (e) {
    window.ipc && window.ipc.postMessage(JSON.stringify({
      type: 'plugin_toast',
      msg: 'Clone failed: ' + e.message
    }));
  }
})();
"#;

/// Smart Sorter & Extractor: extracts & sorts Links, Images, Scripts, Styles, Fonts, Colors, Meta/SEO, DOM stats.
pub const PLUGIN_EXTRACT_JS: &str = r#"
(function() {
  const uniqSort = (arr) => Array.from(new Set(arr.filter(Boolean))).sort();
  const links = uniqSort(Array.from(document.querySelectorAll('a[href]')).map(a => a.href)).slice(0, 120);
  const images = uniqSort(Array.from(document.querySelectorAll('img[src]')).map(i => i.src)).slice(0, 80);
  const scripts = uniqSort(Array.from(document.querySelectorAll('script[src]')).map(s => s.src)).slice(0, 60);
  const styles = uniqSort(Array.from(document.querySelectorAll('link[rel="stylesheet"][href]')).map(l => l.href)).slice(0, 40);
  const headings = Array.from(document.querySelectorAll('h1,h2,h3')).map(h => h.tagName + ': ' + h.innerText.trim().slice(0, 80)).filter(Boolean).slice(0, 40);

  // Sample computed colors & fonts from visible elements
  const colors = new Set();
  const fonts = new Set();
  const els = Array.from(document.querySelectorAll('body,header,nav,main,section,h1,h2,p,a,button')).slice(0, 80);
  for (const el of els) {
    const cs = getComputedStyle(el);
    if (cs.color && cs.color !== 'rgba(0, 0, 0, 0)') colors.add(cs.color);
    if (cs.backgroundColor && cs.backgroundColor !== 'rgba(0, 0, 0, 0)') colors.add(cs.backgroundColor);
    if (cs.fontFamily) fonts.add(cs.fontFamily.split(',')[0].replace(/['"]/g, '').trim());
  }

  const desc = (document.querySelector('meta[name="description"]') || {}).content || '';
  const data = {
    url: location.href,
    title: document.title || '',
    description: desc,
    dom_nodes: document.querySelectorAll('*').length,
    links, images, scripts, styles, headings,
    colors: Array.from(colors).slice(0, 16),
    fonts: Array.from(fonts).slice(0, 10)
  };
  window.ipc && window.ipc.postMessage(JSON.stringify({
    type: 'plugin_extract_result',
    data: data
  }));
})();
"#;

/// Toggle clean dark editorial Reader Mode on any page.
pub const PLUGIN_READER_TOGGLE_JS: &str = r#"
(function() {
  const existing = document.getElementById('__strix_reader');
  if (existing) { existing.remove(); return; }
  const style = document.createElement('style');
  style.id = '__strix_reader';
  style.textContent = `
    html, body { background: #0d1017 !important; color: #e2e8f0 !important; font-family: Georgia, 'Segoe UI', serif !important; line-height: 1.75 !important; }
    nav, aside, footer, [role="banner"], [role="navigation"], [role="complementary"], .sidebar, .ads { display: none !important; }
    main, article, .content, #content { max-width: 740px !important; margin: 32px auto !important; padding: 0 24px !important; font-size: 18px !important; }
    a { color: #38bdf8 !important; }
    img { max-width: 100% !important; height: auto !important; border-radius: 8px !important; }
  `;
  document.head.appendChild(style);
})();
"#;

/// Toggle CSS Layout Wireframe X-Ray outlines on any page.
pub const PLUGIN_XRAY_TOGGLE_JS: &str = r#"
(function() {
  const existing = document.getElementById('__strix_xray');
  if (existing) { existing.remove(); return; }
  const style = document.createElement('style');
  style.id = '__strix_xray';
  style.textContent = `* { outline: 1px solid rgba(56, 189, 248, 0.45) !important; }`;
  document.head.appendChild(style);
})();
"#;

pub fn save_site_clone(host: &str, html: &str) -> Result<PathBuf, String> {
    let dir = if let Ok(custom) = std::env::var("STRIX_CLONES_DIR") {
        PathBuf::from(custom)
    } else if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        PathBuf::from(home).join(".strix").join("clones")
    } else {
        std::env::temp_dir().join("strix-clones")
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe_host: String = host
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' })
        .collect();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let path = dir.join(format!("{}-{}.html", safe_host, ts));
    std::fs::write(&path, html).map_err(|e| e.to_string())?;
    Ok(path)
}
