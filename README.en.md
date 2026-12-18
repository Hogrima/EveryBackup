# EveryBackup Rust native migration

The new native GUI, scheduler, SQLite store and file backup/restore engine are implemented in Rust. The binary runs without Electron or Node.js. Build/packaging helpers may use Node.js.

This is version **2.0.1**, not a feature-equivalent certified replacement of the Electron release. See [Korean documentation](README.ko.md) for naming rules, migration instructions, verified behavior and remaining limitations. Previous Electron documentation is preserved in [docs/legacy](docs/legacy/README.en.md).

## Quick start

Paste into Windows PowerShell. It downloads the latest release installer, **verifies its SHA-256**, then opens the installer.

PowerShell:

```powershell
$d = Join-Path $env:TEMP 'EveryBackup-installer'; gh release download --repo Hogrima/EveryBackup --pattern install.ps1 --dir $d --clobber; if ($LASTEXITCODE -eq 0) { powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $d 'install.ps1') }
```

Command Prompt (cmd):

```bat
gh release download --repo Hogrima/EveryBackup --pattern install.ps1 --dir "%TEMP%\EveryBackup-installer" --clobber && powershell -NoProfile -ExecutionPolicy Bypass -File "%TEMP%\EveryBackup-installer\install.ps1"
```

The repository is private: sign in with [GitHub CLI](https://cli.github.com/) (`gh auth login`) using an account that can read it. Installs per user into `%LOCALAPPDATA%\Programs\EveryBackupRust` without admin rights; settings and history are kept on upgrade. The release holds only the newest Rust installer and the command always installs that version (add `-Silent` for an unattended install). ZIP/7z and archive passwords need 7-Zip. The installer is not code-signed.

To build the installer from source instead (needs Git, Node.js 24+, Rust via `winget install Rustlang.Rustup` and a C toolchain for Rust):

```powershell
$repo = Join-Path $env:USERPROFILE 'EveryBackup'; if (Test-Path -LiteralPath (Join-Path $repo '.git')) { git -C $repo pull --ff-only } else { git clone https://github.com/Hogrima/EveryBackup.git $repo }; if ($LASTEXITCODE -ne 0) { throw 'Git clone/pull failed. Check repository access.' }; Set-Location -LiteralPath $repo; npm.cmd ci; if ($LASTEXITCODE -ne 0) { throw 'npm ci failed.' }; npm.cmd run dist:win; if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }; $v = [regex]::Match((Get-Content -Raw -LiteralPath 'native\Cargo.toml'), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value; Start-Process -FilePath (Join-Path $repo "release\EveryBackup-Rust-Setup-$v-x64.exe")
```

New artifacts: `target/release/everybackup-native.exe`, `release/EveryBackup-Rust-Setup-2.0.1-x64.exe`.

```powershell
node scripts/native.cjs test
node scripts/native.cjs build
node scripts/smoke-native.cjs
```

Old user profiles and backup files are retained. Importing SQLite is read-only and disables imported schedules. Native tray commands, notifications, date filtering, SQLite pagination, retention preview, event editing and manual Full execution are connected. Installer/relogin verification, comprehensive UI/accessibility parity and performance benchmarking remain pending.
