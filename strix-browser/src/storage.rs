use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub title: String,
    pub url: String,
    pub ts: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    pub container: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PersistedState {
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<HistoryEntry>,
    pub saved_tabs: Vec<SavedTab>,
}

fn state_path() -> PathBuf {
    std::env::var("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("StrixBrowser").join("state.json"))
        .unwrap_or_else(|_| PathBuf::from("strix-state.json"))
}

pub fn load() -> PersistedState {
    let p = state_path();
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(st: &PersistedState) {
    let p = state_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(st) {
        let _ = std::fs::write(&p, json);
    }
}

pub fn record_history(st: &mut PersistedState, title: &str, url: &str) {
    if url.is_empty() || url.starts_with("strix://") || url.starts_with("about:") {
        return;
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    st.history.retain(|h| h.url != url);
    st.history.insert(
        0,
        HistoryEntry {
            title: if title.is_empty() { url.into() } else { title.into() },
            url: url.into(),
            ts,
        },
    );
    st.history.truncate(250);
    save(st);
}

pub fn toggle_bookmark(st: &mut PersistedState, title: &str, url: &str) -> bool {
    if url.is_empty() || url.starts_with("strix://") {
        return false;
    }
    if let Some(pos) = st.bookmarks.iter().position(|b| b.url == url) {
        st.bookmarks.remove(pos);
        save(st);
        false
    } else {
        st.bookmarks.insert(
            0,
            Bookmark {
                title: if title.is_empty() { url.into() } else { title.into() },
                url: url.into(),
            },
        );
        save(st);
        true
    }
}
