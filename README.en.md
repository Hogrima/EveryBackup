# EveryBackup Rust native migration

The new native GUI, scheduler, SQLite store and file backup/restore engine are implemented in Rust. The binary runs without Electron or Node.js. Build/packaging helpers may use Node.js.

This is a **2.0.0 development build**, not a feature-equivalent certified replacement of the Electron release. See [Korean documentation](README.ko.md) for naming rules, migration instructions, verified behavior and remaining limitations. Previous Electron documentation is preserved in [docs/legacy](docs/legacy/README.en.md).

New artifacts: `target/release/everybackup-native.exe`, `release/EveryBackup-Rust-Setup-2.0.0-dev-x64.exe`.

```powershell
node scripts/native.cjs test
node scripts/native.cjs build
node scripts/smoke-native.cjs
```

Old user profiles and backup files are retained. Importing SQLite is read-only and disables imported schedules. Native tray commands, notifications, date filtering, SQLite pagination, retention preview, event editing and manual Full execution are connected. Installer/relogin verification, comprehensive UI/accessibility parity and performance benchmarking remain pending.
