# BeeCleaner

High-speed Windows 11 Fluent Material folder sorter, BLAKE3 deep cleaner, and multi-drive storage & video analyzer written in pure Rust.

## Architecture & Visual Design
- **4-Layer Windows 11 Fluent Material UI**:
  - **Mica (`DWMSBT_MAINWINDOW`)**: Native Windows 11 DWM Mica window backdrop & dark/light caption sync.
  - **Acrylic**: Left navigation sidebar, target directory command bar, and live scan telemetry overlays.
  - **Frosted Glass**: `12px` rounded Dashboard KPI cards, drive meters, and Quick Action cards with `170ms` contextual hover transitions.
  - **Solid Surface**: High-contrast controls and `O(visible_rows)` virtualized compact data tables.
  - **Typography & Theme**: Windows 11 `Segoe UI Variable` (`SegUIVar.ttf`) + `Consolas`, disciplined Honey Gold (`#F59E0B`) accent, and a minimal icon-only **Sun / Crescent Moon** toggle.
- **Dashboard (`SYSTEM OVERVIEW`)**: Aggregated system storage, potential cleanup metrics, per-drive NTFS/ReFS usage meters, and Quick Action launchers.
- **Zero-Blocking Rust Engine**:
  - **Win32 `FindFirstFileExW`**: `FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH` kernel directory enumeration with zero extra per-file `stat` syscalls and automatic `\\?\` long-path support.
  - **3-Stage Parallel `BLAKE3` Duplicate Engine**: Exact size bucketing → parallel 8 KB head+tail `BLAKE3` pre-filter → parallel streaming 256-bit `BLAKE3` Merkle-tree verification across all CPU cores.
  - **100% Asynchronous Channels & Atomic Cancellation**: Zero filesystem operations on the UI thread.
- **Auto-Version Bump, Custom Icon & Authenticode Signing**: `deploy.ps1` increments the release version, embeds the multi-DPI `.ico` & PE `VERSIONINFO`, signs `BeeCleaner.exe` with SHA-256 Authenticode, and packages a release `.zip`.

## Build, Sign & Deploy
```powershell
.\deploy.ps1 -DeployTo "$env:USERPROFILE\Downloads" -Launch
```
