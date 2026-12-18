# EveryBackup 1.0.1

> This is the archived Electron 1.0.1 document. The commands below no longer work; see [Quick start in the root README](../../README.en.md#quick-start).

[한국어](README.ko.md) · [English](README.en.md)

EveryBackup is an Electron-based Windows application for local file backups. The 1.0.1 release focuses on real file backup, scheduling, compression, restore, and retention. It is not a complete implementation of every Cobian feature.

## Quick installation

### Build and launch the installer with one command

Run this in Windows PowerShell. Git and Node.js 24 or later are required.

```powershell
$repo = Join-Path $env:USERPROFILE 'EveryBackup'; if (Test-Path -LiteralPath (Join-Path $repo '.git')) { git -C $repo pull --ff-only } else { git clone https://github.com/Hogrima/EveryBackup.git $repo }; if ($LASTEXITCODE -ne 0) { throw 'Git clone/pull failed. Check repository access.' }; Set-Location -LiteralPath $repo; npm.cmd ci; if ($LASTEXITCODE -ne 0) { throw 'npm ci failed.' }; npm.cmd run dist:win; if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }; Start-Process -FilePath (Join-Path $repo 'release\EveryBackup-Setup-1.0.1-x64.exe')
```

This command clones the repository, installs dependencies, builds the x64 NSIS installer, and launches it. The first run may take a few minutes because Electron build files must be downloaded. After installation, Node.js is not required to run the app.

The GitHub repository is currently private, so the account running this command must have read access to the repository.

If the repository is already cloned, run this from the project directory:

```powershell
$repo = Join-Path $env:USERPROFILE 'EveryBackup'; Set-Location -LiteralPath $repo; npm.cmd ci; if ($LASTEXITCODE -ne 0) { throw 'npm ci failed.' }; npm.cmd run dist:win; if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }; Start-Process -FilePath (Join-Path $repo 'release\EveryBackup-Setup-1.0.1-x64.exe')
```

### Run directly in development mode

To inspect the app without creating an installer, use this one-liner:

```powershell
$repo = Join-Path $env:USERPROFILE 'EveryBackup'; if (Test-Path -LiteralPath (Join-Path $repo '.git')) { git -C $repo pull --ff-only } else { git clone https://github.com/Hogrima/EveryBackup.git $repo }; if ($LASTEXITCODE -ne 0) { throw 'Git clone/pull failed. Check repository access.' }; Set-Location -LiteralPath $repo; npm.cmd ci; if ($LASTEXITCODE -ne 0) { throw 'npm ci failed.' }; npm.cmd run dev
```

> The repository is source-focused. `release/`, `out/`, `node_modules/`, test data, and the `백업/` backup folder are intentionally not committed. The installer is generated locally with `npm.cmd run dist:win`.

## Requirements

- Windows
- Git
- Node.js 24 or later
- A separate 7-Zip installation and the path to `7z.exe` for ZIP or 7z backups. The default path is `C:\Program Files\7-Zip\7z.exe`.

## Your first backup

1. In **New backup task**, select the source files or folders and an independent storage folder. Do not place the storage folder inside the source.
2. Choose Full, Incremental, Differential, or Dummy and configure a schedule.
3. If compression is enabled, verify the 7-Zip executable path in **Settings**.
4. Run the task, then select a successful point in **Restore** and restore it into a new folder.
5. Enable **Run at Windows login** and **Start in tray** in **Settings** if scheduled work should be handled after login. Scheduling runs only while the app or tray process is running.

## Features

| Feature | Behavior |
|---|---|
| Full | Snapshot of every selected file and directory |
| Incremental | Compares with the previous successful data backup and preserves required parent chains |
| Differential | Compares with the last successful Full backup |
| Dummy | Runs pre/post/failure/finally events without files |
| Scheduling | Manual, once, interval schedules with a start/end time window, daily, weekly, monthly, and yearly schedules |
| Compression | None, ZIP, or 7z with archive integrity checks |
| Restore | Point-in-time restore into a new or empty folder with a paginated list and task/type/date search, including mixed chains, empty directories, Unicode names, and zero-byte files |
| Archive names | `(task name) YYYY-MM-DD HH-mm-ss (type).zip/7z` for compressed backups |
| Retention | Full generations, age, pins, ancestor protection, previews, and quarantine |
| Filters | glob, regular expression, size, and date include/exclude rules |
| Events | Program and Windows service start/stop events, argument arrays, timeouts, and failure policies |
| State | SQLite WAL, JSON v1 migration, and history/restore preservation after task deletion |
| Help | `?` quick-start and usage dialog with creator Hogrima |

Quarantine moves files into `.quarantine` in the same storage location. It does not free disk space or permanently delete data, and quarantined sets remain restorable. Automatic quarantine is off by default.

## Scope and limitations

Running as a Windows service before login, VSS, FTP/FTPS/SFTP, multiple destinations, backup encryption, SMTP reports, and automatic updates are not included in local 1.0.1. The app handles ordinary files and folders plus content and modification times; it does not provide complete preservation of NTFS ACLs, ADS, EFS, or disk images.

## Development and verification

```powershell
npm.cmd ci
npm.cmd run dev
npm.cmd run check
npm.cmd run smoke:electron
npm.cmd run dist:win
npm.cmd run smoke:packaged
```

`npm.cmd run check` runs the tests, type checking, and production build. `smoke:electron` verifies the development Electron runtime; `smoke:packaged` verifies IPC, the Worker, restore, scheduling, and retention using `release/win-unpacked/EveryBackup.exe`. Verification uses isolated profiles under `.test-data` and does not modify the normal user profile or Windows startup entries.

## Data locations

- Settings and history: `%APPDATA%\EveryBackup\data\everybackup.db`
- Backups: `<selected storage folder>\EveryBackup\<task UUID>\<timestamp>_<type>_<run UUID>`
- Quarantine: `.quarantine` under the task folder

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Feature matrix](docs/FEATURE_MATRIX.md)
- [Verification record](docs/VERIFICATION.md)
- [AI handoff](docs/AI_HANDOFF.md)
- [Windows distribution notes](docs/WINDOWS_DISTRIBUTION.md)
