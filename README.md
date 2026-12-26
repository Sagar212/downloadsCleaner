# BeeCleaner

Minimal, high-speed Windows folder sorter, deep cleaner, and multi-drive video space analyzer written in pure Rust.

## Features
- **Minimal Black Glass & White Glass UI**: Neutral smoked obsidian glass and frosted daylight glass synced with Windows 11 DWM Acrylic, toggled via a minimal **Sun / Crescent Moon** symbol (no cluttered labels).
- **Smart Folder Sorter (`Sort`)**: Auto-picks the directory where `BeeCleaner.exe` is kept (or your pinned default folder), sorts files & subfolders into clean parent categories, and supports 1-click **Undo**.
- **Sorted Category Size Analyzer (`Sizes`)**: Multi-threaded recursive size calculation of all sorted category folders (`Videos`, `Archives`, `Images`, `Documents`, etc.) with proportional usage bars and 1-click Explorer open.
- **Deep Folder Cleaner (`Clean`)** *(inspired by open-source Rust tools Czkawka & dua-cli)*:
  - **3-Stage Exact Duplicate Finder**: Instant size grouping → 8 KB head/tail fast fingerprint → 128-bit streaming content hash; safely removes duplicate copies while preserving originals.
  - **Temp & Junk Cleaner**: Sweeps `.tmp`, `.crdownload`, `.part`, `.bak`, `Thumbs.db`, `.DS_Store`, and broken 0-byte files.
  - **Empty Folder Sweeper** & **Top 50 Space Hogs (Largest Files)**.
- **On-Demand Disk Video Locator (`Videos`)**: Lock-free multi-threaded drive scanner using Win32 directory-entry metadata (`0` extra file-open syscalls) to calculate where video files are stored and total video sizes per drive and per folder on demand.
- **Auto-Version Bump, Custom Icon & Authenticode Signing**: `deploy.ps1` auto-increments the semantic version in `Cargo.toml`, embeds the custom multi-DPI **BeeCleaner** `.ico` & Windows PE `VERSIONINFO` via `build.rs`, signs `BeeCleaner.exe` with an Authenticode certificate, and packages a release `.zip`.

## Build, Sign & Deploy
```powershell
.\deploy.ps1 -DeployTo "$env:USERPROFILE\Downloads" -Launch
```
