# GlassClean v1.0.0

A lightweight, pure-Rust Windows desktop app with a **White Glass & Black Glass** design (Windows 11 DWM Acrylic blur + frosted specular glass panels + native Segoe UI typography) that sorts and moves files and folders into clean parent categories.

## Features
- **White Glass & Black Glass Themes**: Live segmented theme switcher in the header with high-contrast dark slate ink on Frosted White Glass and crisp ice-white ink on Smoked Black Glass, synced with Windows 11 DWM Acrylic backdrop.
- **Auto-Pick or Default Folder**: Uses your saved default folder, or automatically picks the folder where `glass-clean.exe` is kept when no default is set.
- **Smart Categorization**: Organizes files into `Images`, `Videos`, `Audio`, `Documents`, `Archives`, `Programs`, `Code`, and `Others` (optionally grouped into `Category\ext\`), and moves non-category folders into `Folders\`.
- **Safe by Default**:
  - Live preview before moving anything
  - Skips `glass-clean.exe` and `glass-clean.config.json`
  - Auto-renames on collision (never overwrites)
  - One-click **Undo Last Sort**

## Build & Deploy
```powershell
.\deploy.ps1 -DeployTo "$env:USERPROFILE\Downloads" -Launch
```

Or build manually:
```powershell
cargo test
cargo build --release
```

The standalone executable is packaged at `dist\GlassClean-v1.0.0-win64\glass-clean.exe`.
