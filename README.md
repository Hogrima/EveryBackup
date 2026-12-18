# 에브리백업 — Rust 네이티브 전환본

조사 문서 [외장하드 백업 파일 형식](외장하드_백업파일_형식_조사.md)에 맞춘 새 저장 규칙과 Rust/egui 네이티브 구현이다. 새 실행 파일의 UI·스케줄·SQLite 저장·백업/복원 엔진은 Rust이며 Electron/Node.js 런타임 없이 실행한다. Node.js 스크립트는 선택적인 개발/패키징 검사 도구다.

**현재 버전은 2.0.1이다.** 기존 Electron 1.0.1은 소스를 보존했고 `legacy:*` 명령으로 구분했다. 전체 기능 동등성 및 실사용 이전 검증이 끝난 정식 릴리스로 표시하지 않는다.

## 빠른 시작

Windows PowerShell에 아래 한 줄을 붙여 넣으면 GitHub 릴리스에서 최신 설치 파일을 받아 **SHA-256을 확인한 뒤** 설치 프로그램을 엽니다.

```powershell
$d = Join-Path $env:TEMP 'EveryBackup-installer'; gh release download --repo Hogrima/EveryBackup --pattern install.ps1 --dir $d --clobber; if ($LASTEXITCODE -eq 0) { powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $d 'install.ps1') }
```

- 저장소가 비공개이므로 [GitHub CLI](https://cli.github.com/)(`winget install GitHub.cli`)로 저장소 접근 권한이 있는 계정에 로그인(`gh auth login`)해 두어야 합니다.
- 설치 위치: `%LOCALAPPDATA%\Programs\EveryBackupRust` (관리자 권한 불필요). 이전 Rust 버전 위에 덮어 설치되며 설정·백업 기록(`%APPDATA%\EveryBackupRust\data`)은 그대로 유지됩니다.
- 앱이 실행 중이면 트레이 아이콘의 "앱 종료"로 끈 뒤 설치하라고 안내합니다.
- ZIP/7z 압축과 압축 비밀번호에는 7-Zip이 필요합니다. 없으면 설치 도우미가 알려 줍니다(`winget install 7zip.7zip`).
- 코드 서명이 없어 SmartScreen 경고가 나올 수 있습니다. 설치 도우미는 릴리스에 함께 올린 `.sha256`과 다르면 실행하지 않습니다.

GitHub 릴리스에는 **최신 Rust 설치 파일 하나만** 올라가며, 이 명령은 항상 그 최신 버전만 설치합니다(이전 버전·Electron 버전은 설치하지 않음). 설치 화면 없이 설치하려면 마지막에 `-Silent`를 붙입니다.

### 소스에서 직접 빌드해 설치

설치 파일을 직접 만들려면 아래 한 줄을 실행합니다. 저장소를 `%USERPROFILE%\EveryBackup`에 내려받거나 갱신하고, 설치 파일을 빌드한 뒤 실행합니다. Git, Node.js 24 이상, Rust(`winget install Rustlang.Rustup`)와 Rust용 C 빌드 도구가 필요합니다. 저장소 읽기 권한이 있는 계정이어야 합니다.

```powershell
$repo = Join-Path $env:USERPROFILE 'EveryBackup'; if (Test-Path -LiteralPath (Join-Path $repo '.git')) { git -C $repo pull --ff-only } else { git clone https://github.com/Hogrima/EveryBackup.git $repo }; if ($LASTEXITCODE -ne 0) { throw 'Git clone/pull 실패: 저장소 권한을 확인하세요.' }; Set-Location -LiteralPath $repo; npm.cmd ci; if ($LASTEXITCODE -ne 0) { throw 'npm ci 실패' }; npm.cmd run dist:win; if ($LASTEXITCODE -ne 0) { throw '빌드 실패' }; $v = [regex]::Match((Get-Content -Raw -LiteralPath 'native\Cargo.toml'), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value; Start-Process -FilePath (Join-Path $repo "release\EveryBackup-Rust-Setup-$v-x64.exe")
```

### 새 버전 게시 (관리자용)

`native/Cargo.toml`의 버전을 올리고 `docs/release-notes/v<버전>.md`를 쓴 뒤:

```powershell
npm run dist:win
git push
npm run release:github
```

`release:github`는 현재 gh 계정이 저장소 소유자(`Hogrima`)인지, 커밋이 푸시됐는지, 설치 파일 해시가 `.sha256`과 같은지 확인한 다음 `v<버전>` 릴리스(Latest)를 만들고 설치 파일·`.sha256`·`install.ps1`만 올립니다. 이어서 이전 Rust 릴리스를 정리해 GitHub에는 최신 버전만 남깁니다(git 태그는 남겨 언제든 다시 빌드 가능). 같은 버전 릴리스가 이미 있으면 덮어쓰지 않습니다.

## 실행 파일

- Rust 실행 파일: `target/release/everybackup-native.exe`
- 배포용 독립 EXE: `release/EveryBackup-Rust-2.0.1-x64.exe`
- 별도 설치 파일: `release/EveryBackup-Rust-Setup-2.0.1-x64.exe`
- 설치 파일은 서명되지 않았으며 실제 설치/제거/재로그인은 전용 VM 검증 대상이다.
- 압축은 별도 설치한 7-Zip의 `7z.exe`를 사용한다.

## 새 저장 규칙

```text
백업 루트/저장 그룹/작업명 YYYY-MM-DD HH-mm-ss (Full)/
백업 루트/저장 그룹/작업명 YYYY-MM-DD HH-mm-ss (Incremental).7z
백업 루트/저장 그룹/작업명 YYYY-MM-DD HH-mm-ss (Differential).zip
```

예: `G:\Backup\서류관리Full\문서스캔 2026-11-07 11-18-18 (Full).7z`.

저장 그룹과 작업명은 각각 설정한다. 새 이름에는 UUID나 작업명 주위의 괄호를 붙이지 않는다. 같은 초의 이름이 이미 있으면 덮어쓰지 않고 명확히 실패한다. Dummy는 파일을 만들지 않는다. 매니페스트는 그룹의 `.everybackup/<실행 UUID>.json`에 별도로 저장한다. 폴더형 payload는 세트의 `data/s000` 등 원본별 이름 공간을 유지한다. 이름 규칙 적용이 이전 프로그램의 내부 형식·증분 체인 호환을 뜻하지는 않는다.

기존 자료 목록은 하이픈/세미콜론 시간 표기와 Full/Incremental/Differential을 인식한다. 비표준 항목은 유형 미확인으로 표시하고 변경하지 않는다. 조사 대상 G:의 실제 파일을 이번 개발/테스트에서 수정하거나 재명명하지 않았다.

## 기존 EveryBackup에서 이전

Rust는 `%APPDATA%\EveryBackupRust\data`에 별도 프로필을 사용한다. 설정 화면의 SQLite 가져오기로 기존 `%APPDATA%\EveryBackup\data\everybackup.db`를 읽을 수 있다. 먼저 기존 앱을 정상 종료한다. 비어 있는 Rust 프로필만 가져오기를 허용하며, 가져온 작업의 예약은 기본 비활성이다. 원본 SQLite 파일을 덮어쓰지 않는다.

기존 v1 매니페스트/기존 압축 이름을 읽는 코드를 유지했다. 새 레이아웃의 fingerprint가 달라지므로 첫 Rust 증분/차등은 새 Full을 만든다. 이 문서만으로 모든 기존 백업의 복원 가능성을 보증하지 않으며, 선택한 실제 세트의 독립된 폴더 복원 확인이 필요하다.

## 빌드와 검사

Rust와 Windows용 C 빌드 도구가 필요하다. 이 작업 환경은 프로젝트 `.tools`의 Rust GNU 및 GCC를 사용한다. 시스템 PATH는 변경하지 않았다. 설치한 Rust/MSVC 도구가 있다면 일반 Cargo 명령으로도 빌드할 수 있다.

```powershell
cargo test --locked
cargo build --release --locked
```

프로젝트 전용 도구를 사용하는 명령:

```powershell
node scripts/native.cjs check
node scripts/native.cjs test
node scripts/native.cjs build
node scripts/smoke-native.cjs
```

`npm run dev`, `npm run check`, `npm run build`, `npm run dist:win`은 Rust 경로를 사용한다. NSIS 설치 파일 생성에는 기존 개발 의존성의 패키징 도구를 사용한다. `.tools`는 빌드용으로만 필요하며 배포 실행 파일에는 포함되지 않는다.

## 검증 범위와 남은 차이

Rust 파일 통합 검사: 이름 인식, 그룹/작업명 분리, 중복 이름 보존, 혼합 체인 복원, 구형 v1 폴더 복원, 읽기 전용 SQLite 가져오기, 원본 내부 복원 거부, 취소, 손상 기준점 거부, 고정/격리 후 복원, ZIP/7z 실제 복원, 마무리 이벤트 실패 시 미커밋, 48시간 구형 간격 보존을 다룬다.

최종 결과는 Rust 통합 검사 **23/23**, 최적화 EXE GUI **40프레임·트레이 숨김/복귀**, 설치 파일 내장 EXE 해시 일치다. GUI 화면의 한글과 설정·작업 편집은 별도로 열어 확인했다. 검증 수치와 제외 항목은 [VERIFICATION.md](docs/VERIFICATION.md)를 따른다.

트레이 상주·열기/취소/종료 메뉴·시작 시 숨김·Windows 결과 알림, 작업 복제·수동 Full, 날짜 검색·SQLite 페이지 조회, 복원 폴더 제안, 수동 보관 미리보기·변경된 계획 거부, 프로그램/서비스 이벤트 편집을 Rust로 연결했다. 창을 닫을 때 트레이로 계속 실행할지는 설정에서 선택한다. 트레이를 사용할 수 없으면 창을 숨기지 않고 이유를 표시한다.

실제 설치/제거/재로그인 자동 실행, 실사용 자료 이전, 다중 DPI·접근성 및 대규모 성능은 별도 검증 대상이다. VSS·로그인 전 서비스·원격 전송·다중 목적지·암호화는 제공하지 않는다. 이전 Electron 앱을 제거하거나 기존 사용자 백업을 옮기는 작업은 자동 수행하지 않는다.

[전환 설계·검증 기록](docs/RUST-MIGRATION.md) · [기존 Electron 문서 보존본](docs/legacy/README.ko.md)
