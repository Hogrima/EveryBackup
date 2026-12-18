# 에브리백업 (EveryBackup) 1.0.1

> 이 문서는 이전 Electron 1.0.1 기록입니다. 아래 설치 명령은 더 이상 동작하지 않습니다. 현재 설치 방법은 [루트 README의 빠른 시작](../../README.md#빠른-시작)을 따르세요.

[한국어](README.ko.md) · [English](README.en.md)

Electron 기반 Windows 로컬 파일 백업 앱입니다. 실제 파일 백업·예약·압축·복원·보관에 집중한 로컬 1.0.1 릴리스이며, Cobian의 모든 기능이 완성된 버전은 아닙니다.

## 간편 설치

### 설치 프로그램을 빌드하고 실행하는 한 줄 명령

Windows PowerShell에서 실행하세요. Git과 Node.js 24 이상이 필요합니다.

```powershell
$repo = Join-Path $env:USERPROFILE 'EveryBackup'; if (Test-Path -LiteralPath (Join-Path $repo '.git')) { git -C $repo pull --ff-only } else { git clone https://github.com/Hogrima/EveryBackup.git $repo }; if ($LASTEXITCODE -ne 0) { throw 'Git clone/pull 실패: 저장소 권한을 확인하세요.' }; Set-Location -LiteralPath $repo; npm.cmd ci; if ($LASTEXITCODE -ne 0) { throw 'npm ci 실패' }; npm.cmd run dist:win; if ($LASTEXITCODE -ne 0) { throw '빌드 실패' }; Start-Process -FilePath (Join-Path $repo 'release\EveryBackup-Setup-1.0.1-x64.exe')
```

이 명령은 저장소를 내려받고 의존성을 설치한 다음 x64 NSIS 설치 프로그램을 생성해 실행합니다. 첫 실행은 Electron 빌드 파일을 내려받기 때문에 시간이 걸릴 수 있습니다. 설치 후에는 Node.js가 없어도 앱을 실행할 수 있습니다.

현재 GitHub 저장소는 비공개이므로 명령을 실행하는 계정에 저장소 읽기 권한이 필요합니다.

저장소를 이미 내려받았다면 프로젝트 폴더에서 다음만 실행하면 됩니다.

```powershell
$repo = Join-Path $env:USERPROFILE 'EveryBackup'; Set-Location -LiteralPath $repo; npm.cmd ci; if ($LASTEXITCODE -ne 0) { throw 'npm ci 실패' }; npm.cmd run dist:win; if ($LASTEXITCODE -ne 0) { throw '빌드 실패' }; Start-Process -FilePath (Join-Path $repo 'release\EveryBackup-Setup-1.0.1-x64.exe')
```

### 개발 모드로 바로 실행

설치 프로그램을 만들지 않고 확인하려면 다음 한 줄을 사용하세요.

```powershell
$repo = Join-Path $env:USERPROFILE 'EveryBackup'; if (Test-Path -LiteralPath (Join-Path $repo '.git')) { git -C $repo pull --ff-only } else { git clone https://github.com/Hogrima/EveryBackup.git $repo }; if ($LASTEXITCODE -ne 0) { throw 'Git clone/pull 실패: 저장소 권한을 확인하세요.' }; Set-Location -LiteralPath $repo; npm.cmd ci; if ($LASTEXITCODE -ne 0) { throw 'npm ci 실패' }; npm.cmd run dev
```

> 현재 저장소는 소스 중심으로 관리하며 `release/`, `out/`, `node_modules/`, 테스트 데이터와 `백업/` 폴더는 커밋하지 않습니다. 설치 프로그램은 `npm.cmd run dist:win`으로 로컬에서 생성합니다.

## 요구 사항

- Windows
- Git
- Node.js 24 이상
- ZIP·7z 압축을 사용하려면 별도 설치된 7-Zip과 `7z.exe` 경로. 기본 경로는 `C:\Program Files\7-Zip\7z.exe`입니다.

## 첫 백업

1. **새 백업 작업**에서 원본 파일/폴더와 독립된 저장 폴더를 지정합니다. 저장 폴더를 원본 안에 두지 마세요.
2. Full, Incremental, Differential 또는 Dummy와 스케줄을 선택합니다.
3. 압축을 사용할 경우 **설정**에서 7-Zip 실행 파일 경로를 확인합니다.
4. 작업을 실행한 뒤 **복원**에서 성공한 시점을 선택해 새 폴더로 복원합니다.
5. **설정 → Windows 로그인 시 자동 실행**과 **트레이에서 시작**을 켜면 로그인 후 예약을 처리할 수 있습니다. 예약은 앱 또는 트레이가 실행 중일 때 동작합니다.

## 제공 기능

| 기능 | 동작 |
|---|---|
| Full | 모든 대상 파일과 폴더의 스냅샷 |
| Incremental | 직전 성공 데이터 백업과 비교하고 필요한 부모 체인 보존 |
| Differential | 마지막 성공 Full과 비교 |
| Dummy | 파일 없이 pre/post/failure/finally 이벤트 실행 |
| 예약 | 수동, 한 번, 시간대(시작·종료) 포함 분 간격, 매일, 매주, 매월, 매년 |
| 압축 | 무압축, ZIP, 7z 및 압축 무결성 검사 |
| 복원 | 새 폴더 또는 빈 폴더에 시점 복원; 페이지화된 목록, 작업명·유형·날짜 검색, 혼합 체인·빈 폴더·한글·0바이트 파일 지원 |
| 파일명 | `(작업명) YYYY-MM-DD HH-mm-ss (유형).zip/7z` 형식의 압축 파일명 |
| 보관 | Full 세대·기간·고정 및 조상 보호, 계획 미리보기, 격리 |
| 필터 | glob, 정규식, 크기, 날짜 기반 포함·제외 규칙 |
| 이벤트 | 프로그램 및 Windows 서비스 시작/중지, 인자 배열, 시간 제한, 실패 정책 |
| 상태 저장 | SQLite WAL, JSON v1 이전, 삭제한 작업의 이력·복원 보존 |
| 도움말 | `?` 버튼의 간편 사용법과 제작자 Hogrima 표시 |

격리는 파일을 같은 저장소의 `.quarantine`으로 이동합니다. 디스크 공간을 확보하거나 영구 삭제하지 않으며, 격리된 세트도 복원할 수 있습니다. 자동 격리는 기본적으로 꺼져 있습니다.

## 지원 범위

Windows 서비스로 로그인 전에 실행, VSS, FTP/FTPS/SFTP, 다중 목적지, 백업 암호화, SMTP 보고, 자동 업데이트는 로컬 1.0.1에서 지원하지 않습니다. 일반 파일·폴더의 내용과 수정 시각을 다루며 NTFS ACL·ADS·EFS의 완전한 보존이나 디스크 이미지는 제공하지 않습니다.

## 개발 및 검증

```powershell
npm.cmd ci
npm.cmd run dev
npm.cmd run check
npm.cmd run smoke:electron
npm.cmd run dist:win
npm.cmd run smoke:packaged
```

`npm.cmd run check`는 테스트·타입 검사·프로덕션 빌드를 실행합니다. `smoke:electron`은 개발 Electron, `smoke:packaged`는 `release/win-unpacked/EveryBackup.exe`에서 IPC·Worker·복원·예약·보관을 확인합니다. 검증은 `.test-data` 아래 격리 프로필을 사용하며 사용자의 정상 프로필이나 Windows 시작 프로그램을 변경하지 않습니다.

## 저장 위치

- 설정·이력: `%APPDATA%\EveryBackup\data\everybackup.db`
- 백업: `<선택한 저장 폴더>\EveryBackup\<작업 UUID>\<시각>_<타입>_<실행 UUID>`
- 격리: 해당 작업 폴더의 `.quarantine`

## 문서

- [현재 설계](docs/ARCHITECTURE.md)
- [기능 추적표](docs/FEATURE_MATRIX.md)
- [검증 기록](docs/VERIFICATION.md)
- [후속 AI 개발 지시](docs/AI_HANDOFF.md)
- [Windows 배포 문서](docs/WINDOWS_DISTRIBUTION.md)
