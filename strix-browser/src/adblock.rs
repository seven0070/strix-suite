/// Native Rust URL-level tracker/ad filter + lightweight in-page blocker script.

pub const BLOCKED_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "googletagmanager.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "facebook.net/en_US/fbevents",
    "connect.facebook.net",
    "analytics.tiktok.com",
    "ads-twitter.com",
    "static.ads-twitter.com",
    "amazon-adsystem.com",
    "adnxs.com",
    "taboola.com",
    "outbrain.com",
    "criteo.com",
    "criteo.net",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "scorecardresearch.com",
    "quantserve.com",
    "hotjar.com",
    "clarity.ms",
    "mixpanel.com",
    "segment.io",
    "sentry.io",
    "ads.yahoo.com",
    "adroll.com",
    "popads.net",
    "propellerads.com",
    "zedo.com",
    "mgid.com",
];

pub fn is_blocked_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    BLOCKED_DOMAINS.iter().any(|d| lower.contains(d))
}

/// Injected at document_start into every tab when AdBlock is enabled.
/// Intercepts tracker/ad fetch & XHR calls and hides common ad slots with zero layout thrash.
pub const ADBLOCK_INIT_SCRIPT: &str = r#"
(function() {
  if (window.__strixAdblockInstalled) return;
  window.__strixAdblockInstalled = true;
  const blocked = [
    'doubleclick.net','googlesyndication.com','googleadservices.com','google-analytics.com',
    'googletagmanager.com','adservice.google','amazon-adsystem.com','adnxs.com',
    'taboola.com','outbrain.com','criteo.com','pubmatic.com','rubiconproject.com',
    'scorecardresearch.com','quantserve.com','hotjar.com','clarity.ms','popads.net',
    'ads-twitter.com','analytics.tiktok.com','adroll.com','mgid.com'
  ];
  const isBlocked = (u) => {
    if (!u || typeof u !== 'string') return false;
    const s = u.toLowerCase();
    for (let i = 0; i < blocked.length; i++) {
      if (s.indexOf(blocked[i]) !== -1) return true;
    }
    return false;
  };
  const origFetch = window.fetch;
  if (origFetch) {
    window.fetch = function(input, init) {
      const url = typeof input === 'string' ? input : (input && input.url);
      if (isBlocked(url)) {
        return Promise.resolve(new Response('', { status: 204 }));
      }
      return origFetch.apply(this, arguments);
    };
  }
  const origOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function(method, url) {
    if (isBlocked(url)) {
      this.__strixBlocked = true;
      return;
    }
    return origOpen.apply(this, arguments);
  };
  const origSend = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.send = function() {
    if (this.__strixBlocked) return;
    return origSend.apply(this, arguments);
  };
  const style = document.createElement('style');
  style.textContent = [
    'ins.adsbygoogle', '[id^="google_ads_iframe"]', '[id^="div-gpt-ad"]',
    '.adsbygoogle', '.ad-container', '.ad-banner', '.sponsored-ad',
    'ytd-ad-slot-renderer', 'ytd-promoted-sparkles-web-renderer',
    '#masthead-ad', '.video-ads.ytp-ad-module'
  ].join(',') + '{ display: none !important; visibility: hidden !important; }';
  (document.head || document.documentElement).appendChild(style);
})();
"#;

/// Keyboard shortcut forwarder injected into every content tab so Ctrl+T/W/L/K/\ work everywhere.
pub const KEYBIND_INIT_SCRIPT: &str = r#"
(function() {
  if (window.__strixKeysInstalled) return;
  window.__strixKeysInstalled = true;
  window.addEventListener('keydown', function(e) {
    if (e.ctrlKey && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === 't' || k === 'w' || k === 'l' || k === 'k' || k === '\\' || k === 'r' || k === 'f' || k === 'h' || k === '=' || k === '+' || k === '-' || k === '0') {
        e.preventDefault();
        window.ipc && window.ipc.postMessage(JSON.stringify({ type: 'shortcut', key: k }));
      }
    } else if (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault();
      window.ipc && window.ipc.postMessage(JSON.stringify({
        type: 'shortcut',
        key: e.key === 'ArrowLeft' ? 'back' : 'forward'
      }));
    }
  }, true);
})();
"#;
