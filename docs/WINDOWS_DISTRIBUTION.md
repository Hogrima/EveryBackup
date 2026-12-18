# Rust 전환 배포 안내 (2026-11-07)

현재 기본 배포는 `npm run dist:win`으로 만드는 `release/EveryBackup-Rust-Setup-2.0.1-x64.exe`와 독립 실행 파일 `release/EveryBackup-Rust-2.0.1-x64.exe`다. 실행 PC에는 Rust/Node.js/Electron 설치가 필요 없다. ZIP/7z를 사용할 때만 별도 7-Zip 실행 파일을 설정한다. 이전 배포 파일(1.0.x Electron, 2.0.0-dev)은 `release/old/`에 보관한다. 파일 이름의 버전은 `native/Cargo.toml`에서 읽는다.

설치 파일은 현재 사용자 `%LOCALAPPDATA%\Programs\EveryBackupRust`에 설치하며, 별도 `%APPDATA%\EveryBackupRust\data`를 사용한다. 앱 설정에서 로그인 자동 실행을 저장해야 등록된다. 설치 자체로 자동 실행을 켜지 않는다. 제거기는 앱 실행 파일·바로가기·자체 시작 항목만 대상으로 하며 사용자 프로필/백업을 재귀 삭제하지 않는다.

GitHub 배포: `npm run release:github`가 `v<버전>` 릴리스에 설치 파일·`.sha256`·`scripts/install.ps1`만 올리고 이전 Rust 릴리스를 정리해 최신 버전만 남긴다(소유자 `Hogrima` 계정·푸시된 커밋·해시 일치를 확인, 같은 버전은 덮어쓰지 않음, git 태그는 유지). 독립 실행 EXE는 로컬 `release/`에만 만든다. 사용자는 README의 한 줄 명령으로 `install.ps1`을 받아 실행하며, 이 스크립트는 최신 릴리스의 Rust 설치 파일만 대상으로 하고 로그인된 GitHub CLI(비공개 저장소) 또는 익명 HTTPS(공개 저장소)로 받고 SHA-256이 다르면 실행하지 않는다. 릴리스 노트는 `docs/release-notes/`에 둔다.

생성된 SHA-256은 각 `.exe.sha256`에 저장한다. 코드 서명과 전용 VM의 실제 설치/제거/업그레이드/재로그인은 아직 검증하지 않았다. 아래는 이전 Electron 배포 기록이다.

---

# Windows 배포 — 로컬 1.0.1

- 설치 파일: `release/EveryBackup-Setup-1.0.1-x64.exe`
- 설치 없이 실행: `release/win-unpacked/EveryBackup.exe` (폴더 전체 필요)
- 제품 이름: 에브리백업; appId: kr.everybackup.desktop
- 한국어/영어 NSIS x64 설치 마법사, 설치 경로 선택, 시작 메뉴·바탕화면 바로가기, 제거 항목
- 기본 사용자 설치. Windows 서비스는 설치하지 않음
- 사용자 데이터/백업 자동 삭제 안 함 (`deleteAppDataOnUninstall: false`)
- 코드 서명 및 자동 업데이트 미지원
- 지정 간격 예약은 시작·종료 시각과 분 간격을 함께 저장한다.
- ZIP/7z 백업은 작업명·백업 시각·유형이 포함된 파일명을 사용한다.

## 빌드와 실행 검사

```powershell
npm run check
npm run smoke:electron
npm run dist:win
npm run smoke:packaged
```

검증 스크립트는 .test-data에 별도 프로필을 만들고 실제 앱의 허용 IPC를 통해 작업을 저장·실행·복원한다. 개발/packaged 상태를 직접 확인하고 JSON 증거와 스크린샷을 남긴다. 테스트용 원격 디버깅 포트는 루프백 주소에서 해당 테스트 프로세스에만 사용하며 일반 앱 시작에서는 열지 않는다.

개발/packaged 실행 검사는 설치 마법사를 실행하거나 실제 Windows 재로그인을 한 검사가 아니다. 실행 결과와 파일 해시는 VERIFICATION에 기록한다. electron-builder의 “signing” 로그만으로 서명되었다고 보고하지 않는다.

## 사용자 자동 실행

설치된 앱의 설정에서 로그인 시 자동 실행/트레이 시작을 선택한다. Electron `app.setLoginItemSettings`에 해당 실행 파일 경로와 --hidden 인자를 전달한다. DB 저장 실패 시 이전 자동 실행 의도로 롤백한다. Windows 정책이나 작업 관리자가 외부에서 비활성화한 상태의 실시간 동기화는 제공하지 않는다.

앱/트레이 종료 시 예약 처리가 멈춘다. 종료는 진행 중인 백업/복원을 취소하고 결과 저장을 기다린다. 로그아웃·절전·전원 꺼짐 중 백업하지 않는다. 다시 실행하면 놓친 예약은 작업별 한 번으로 병합한다.

## 압축 도구

7-Zip은 동봉하지 않았다. 별도 설치의 7z.exe 및 같은 디렉터리의 런타임 파일을 사용한다. 압축 생성 실패나 경고 종료 코드는 성공으로 처리하지 않는다. 비밀번호를 7z 명령줄에 붙이는 기능은 없다.

## 전용 VM에서 남은 확인

실제 NSIS 설치/업데이트/제거, 바로가기, 기존 사용자 데이터 보존, 시작 프로그램 켜기/끄기 및 재로그인, 설치 중 실행 중단/롤백, Windows 10 및 추가 Windows 11 환경, 4GB+ 파일과 UNC, 하드웨어 오류/권한/전원 장애는 별도 검증 대상이다. 사용자 PC의 실사용 설치·시작 프로그램·서비스를 테스트 목적으로 변경하지 않는다.
