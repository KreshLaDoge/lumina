<div align="center">

# Lumina

**A sleek, cross-platform desktop hub in Rust for Antigravity & Gemini quotas, Google Colab Compute Units, GCP project switching, local AI runtimes, and developer tools.**

[![Release](https://img.shields.io/github/v/release/KreshLaDoge/lumina?style=flat-square&color=4E8DF5)](https://github.com/KreshLaDoge/lumina/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/KreshLaDoge/lumina/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/KreshLaDoge/lumina/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-10B981?style=flat-square)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/Rust-eframe%20%2F%20egui-F97316?style=flat-square)](https://www.rust-lang.org)
[![Platforms](https://img.shields.io/badge/Platforms-Linux%20%7C%20macOS%20%7C%20Windows-8B5CF6?style=flat-square)](#download--install)

<br />

<img src="assets/preview.png" width="420" alt="Lumina Desktop Hub" />

</div>

---

## Download & Install

Pre-built native binaries for **Linux**, **macOS (Apple Silicon & Intel)**, and **Windows** are published on the [GitHub Releases](https://github.com/KreshLaDoge/lumina/releases/latest) page:

| Platform | Architecture | Release Archive |
|---|---|---|
| **Linux** | `x86_64` | `lumina-v1.0.0-linux-x86_64.tar.gz` |
| **macOS** | Apple Silicon (`aarch64`) | `lumina-v1.0.0-macos-aarch64.tar.gz` |
| **macOS** | Intel (`x86_64`) | `lumina-v1.0.0-macos-x86_64.tar.gz` |
| **Windows** | `x86_64` | `lumina-v1.0.0-windows-x86_64.zip` |

Verify downloads against `SHA256SUMS.txt` attached to each release.

### Quick Start

- **Linux (`x86_64`)**:
  ```bash
  tar -xzf lumina-v1.0.0-linux-x86_64.tar.gz
  ./lumina
  ```
- **macOS (`aarch64` / `x86_64`)**:
  ```bash
  tar -xzf lumina-v1.0.0-macos-aarch64.tar.gz
  xattr -dr com.apple.quarantine ./lumina   # unsigned release binary
  ./lumina
  ```
- **Windows (`x86_64`)**: Extract `lumina-v1.0.0-windows-x86_64.zip` and double-click `lumina.exe` (runs cleanly without a console window).

---

## Features

### Hero Live Telemetry Cards
- **Antigravity & Gemini Quotas (`LIVE · agy`)**
  - Auto-detects the Antigravity CLI (`agy`) across `PATH` and standard install folders (or via a custom override in Settings).
  - Live **Gemini Models** and **Claude & GPT** 5-hour & weekly quota meters with relative reset countdowns, smart color transitions (Blue/Teal → Amber `< 25%` → Rose `< 10%`), hover model tooltips, and paid-tier unlock detection (`Paid AI Plan` vs `Free / Starter`).
  - Supports 1-click **Sign in (`agy`)** / **Sign out (`agy`)**, optional Flow / Whisk / Veo AI credits tracking via **Paste Sync** from `one.google.com/ai` or preset tier chips, plus `Vertex AI` and `Gemini API` enabled indicators.
- **Google Colab Live Compute (`LIVE`)**
  - Queries `colab.pa.googleapis.com/v1/user-info` and `colab.research.google.com/tun/m/ccu-info` via ADC OAuth (`Connect Colab`) for live remaining Compute Units (CU), glowing radial gauge, subscription tier (`Colab Pro`, `Colab Pro+`, `Free`), live hourly burn rate, and **estimated hours remaining** while active.
  - Highlights active runtime burn in amber with a 1-click **Stop All VMs** safety button (`colab stop --all`) when `colab` CLI is installed and runtimes are running.
  - Displays color-coded eligible GPU & TPU chips (`H100`, `A100`, `G4`, `L4`, `T4`, `V6E1`, `V5E1`).

### Segmented Workspace (`Hub` | `Toolkit`)
- **`Hub` Tab**
  - **Project-Aware Quick Launch Bar**: Glowing pinned pills (visible in both Compact and Expanded modes) that automatically append `?project=<active-project>` for Google Cloud Console, Vertex AI Studio, Cloud Run, Logs Explorer, and Cloud Shell.
  - **Google Cloud & Local AI Strip**: One-click Google sign-in, account switching, sign out, interactive GCP project selector + 1-click Project ID copy, open billing account badge, live GCP status indicator, plus live **Local AI & Dev Environment** badges (`Ollama` model count, `LM Studio`, detected API key env var names, and installed CLIs).
  - **Searchable Responsive Product Hub**: Adapts cleanly between 2 columns (compact width) and 3 columns (`>= 640px`), includes `Gemini`, `Flow`, `Stitch`, `NotebookLM`, `Whisk`, `Jules`, `Google AI Studio`, `Google Colab`, `Firebase Studio`, `Cloud Console`, `Vertex AI Studio`, `Cloud Run`, `Logs Explorer`, `Antigravity Docs`, and supports custom links & favorite pinning.
- **`Toolkit` Tab**
  - **Prompt Scratchpad & Live Token / Cost Estimator**: Persisted multi-line scratchpad with live character, word, and `~token` counts plus instant input cost estimates for **Gemini Flash**, **Gemini Pro**, and **Claude Sonnet**, with 1-click **Copy**, **Clear**, **Gemini**, and **AI Studio** launch buttons.
  - **1-Click Dev Command Snippets**: Project-aware copyable commands (`gcloud config set project ...`, `export GOOGLE_CLOUD_PROJECT=...`, `gcloud auth print-access-token`, `agy usage --json`, `colab usage`, `colab stop --all`, `colab` ADC login) with instant clipboard checkmark & toast feedback.
  - **Local Environment Inspector**: Lists live local AI runtimes (Ollama loaded models on `:11434`, LM Studio on `:1234`), detected AI API key environment variable names (names only — never values), and installed developer CLIs (`agy`, `gcloud`, `colab`, `firebase`, `docker`, `uv`).

### Power-User Controls
- **Instant Command Palette (`Ctrl+K` / `Cmd+K`)**: Fuzzy search across all product links (project-aware), GCP projects (switches active project), dev snippets (copies command), and widget actions with full keyboard navigation.
- **Periodic Auto-Refresh**: Background telemetry refresh on a configurable cadence (default 5 minutes, adjustable or disableable in Settings) with next-sync countdown on the Refresh button tooltip.
- **Frameless Desktop Widget**: Smooth 8-way edge/corner resizing with a bottom-right resize grip, draggable title bar (double-click to toggle Compact / Expanded mode), Always-on-Top pin, and instant **Obsidian Dark** / **Frost Light** theme switching.

---

## Setup & Authentication

Lumina works out of the box as a product hub and prompt toolkit, and unlocks live telemetry automatically when your local CLIs are signed in:

1. **Antigravity CLI (`agy`)** — for live Gemini & 3P model quotas:
   ```bash
   agy login
   ```
   *(Or click **Sign in (agy)** directly inside the Antigravity & Gemini card.)*
2. **Google Cloud SDK (`gcloud`)** — for GCP account, project switcher, billing account & Colab OAuth:
   ```bash
   gcloud auth login
   ```
   *(Or click **Sign in with Google** inside the Google Cloud & Local AI card.)*
3. **Google Colab Live CU** — click **Connect Colab** inside the Colab card (runs `gcloud auth application-default login` with the `colaboratory` scope).

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+K` / `Cmd+K` | Open or close the Command Palette |
| `/` | Focus the Product Hub search bar |
| `Up` / `Down` + `Enter` | Navigate and run items in the Command Palette |
| `Esc` | Close Command Palette / Settings modal, or clear search |

---

## Configuration File Locations

Preferences, custom links, pinned items, and your prompt scratchpad are stored locally in `config.json`:

- **Linux**: `~/.config/Lumina/config.json` (or `$XDG_CONFIG_HOME/Lumina/config.json`)
- **macOS**: `~/Library/Application Support/dev.lumina.Lumina/config.json`
- **Windows**: `%APPDATA%\lumina\Lumina\config\config.json`

---

## Build from Source

Requires Rust (`cargo` / `rustc` 1.75+):

```bash
git clone https://github.com/KreshLaDoge/lumina.git
cd lumina
cargo run --release
```

### Linux System Dependencies

On Debian/Ubuntu-based distros, ensure OpenGL / X11 / Wayland / GTK3 headers are available when compiling from source:

```bash
sudo apt-get update && sudo apt-get install -y \
  pkg-config libxkbcommon-dev libwayland-dev libgl1-mesa-dev \
  libx11-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libgtk-3-dev
```

### Tests & Lint

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

---

## Privacy & Security

- **Local-first**: Lumina runs entirely on your machine with zero telemetry or analytics servers of its own.
- **In-memory tokens only**: Access tokens retrieved from `gcloud auth application-default print-access-token` are held strictly in memory for the single Colab API request and are never written to disk, logged, or displayed.
- **Env var names only**: API key environment checks (`GEMINI_API_KEY`, `GOOGLE_API_KEY`, `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`) verify only whether a variable is set — secret values are never read or exposed.

---

## License

Released under the [MIT License](LICENSE).
