# GlassClean v1.0.0

A lightweight, pure-Rust Windows desktop app with a glassmorphism UI (Windows 11 Acrylic backdrop + frosted glass panels) that sorts and moves files and folders into clean parent categories.

## Features
- **Auto-Pick or Default Folder**: Uses your saved default folder, or automatically picks the folder where `glass-clean.exe` is kept when no default is set.
- **Smart Categorization**: Organizes files into `Images`, `Videos`, `Audio`, `Documents`, `Archives`, `Programs`, `Code`, and `Others` (optionally grouped into `Category\ext\`), and moves non-category folders into `Folders\`.
- **Safe by Default**:
  - Live preview before moving anything
  - Skips `glass-clean.exe` and `glass-clean.config.json`
  - Auto-renames on collision (never overwrites)
  - One-click **Undo Last Sort**

## Build & Run
```powershell
cargo test
cargo build --release
```

The standalone executable will be at `target\release\glass-clean.exe`.
