# Strix Suite

A lightweight, native Rust toolkit for fast browsing, daemonless OCI containers, system control, and Claude CLI wrapping — built to run locally across any project or remotely in GitHub Codespaces / Linux / Windows environments.

## Components

| Tool | Path | Description |
| :--- | :--- | :--- |
| **`strix-browser`** | `strix-browser/` | Native Rust desktop browser with built-in adblock (`adblock.rs`), `strix-box` container bridge (`box_bridge.rs`), custom UI (`ui.rs`), plugins (`plugins.rs`), storage, and telemetry. |
| **`strix-box`** | `strix-box/` | Daemonless Rust OCI container engine (0 MB idle RAM, ~8 ms cold start) with Windows + WSL2/Linux binaries and a drop-in `docker` shim. |
| **`strix-ctl`** | `strix-ctl/` | Fast Rust system optimizer, parallel disk-usage auditor, and reversible Windows tuning script (`scripts/admin-tune.ps1`). |
| **`strix-claude`** | `strix-claude/` | Rust wrapper for launching and routing Claude Code / `free-claude-code` sessions cleanly. |

---

## Quick Install (Prebuilt Binaries from GitHub Releases)

### Windows (PowerShell)
```powershell
irm https://raw.githubusercontent.com/seven0070/strix-suite/main/install.ps1 | iex
```
Installs `strix-browser.exe`, `strix-box.exe` (+ `docker.exe` shim), `strix-ctl.exe`, and `strix-claude.exe` into `%USERPROFILE%\.local\bin` and ensures it is on your `PATH`.

### Linux / WSL2 / GitHub Codespaces (Bash)
```bash
curl -fsSL https://raw.githubusercontent.com/seven0070/strix-suite/main/install.sh | bash
```
Installs `strix-box` into `~/.local/bin` (and optionally symlinks `docker -> strix-box` when `STRIX_DOCKER_SHIM=1` is set).

---

## Building from Source

Requires Rust (`rustup` / `cargo`).

```bash
git clone https://github.com/seven0070/strix-suite.git
cd strix-suite

# Windows binaries
cargo build --release --manifest-path strix-browser/Cargo.toml
cargo build --release --manifest-path strix-box/win/Cargo.toml
cargo build --release --manifest-path strix-ctl/Cargo.toml
cargo build --release --manifest-path strix-claude/Cargo.toml

# Linux / WSL2 OCI runtime
cargo build --release --manifest-path strix-box/linux/Cargo.toml
```

## Environment Variables
- `STRIX_CLONES_DIR` — Override where `strix-browser` saves cloned HTML snapshots (defaults to `~/.strix/clones`).
- `STRIX_DOCKER_SHIM=1` — Used by `install.sh` to symlink `docker` to `strix-box`.
