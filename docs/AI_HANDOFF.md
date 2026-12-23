# 후속 AI 개발 지시 — 로컬 1.0 이후

## 2026-11-07 Rust 개발 인계 (이 절이 현재 기준)

사용자가 전체 Rust 전환을 요청했다. 활성 코드는 `native/`, 이전 Electron 코드는 보존된 `src/`다. 먼저 [RUST-MIGRATION.md](RUST-MIGRATION.md)와 [FEATURE_MATRIX.md](FEATURE_MATRIX.md)의 Rust 표, `docs/rust`의 실제 결과를 읽는다. 기본 명령은 `npm run check`, `npm run dist:win`, `npm run smoke:native`다. 기존 Electron 작업에만 `legacy:*`를 사용한다.

- 새 이름 규칙과 `storageGroup`(하위 폴더, 빈 값 = 저장 폴더에 바로 저장. DB v4에서 기존 빈 값은 작업명으로 채움), 매니페스트 v2의 `payloadPath`/`sourceRoots`를 유지한다. Cobian 이름 인식은 Cobian 체인 복원을 뜻하지 않는다.
- Rust 사용자 프로필을 기존 Electron 프로필과 합치거나 가져온 예약을 자동 활성화하지 않는다. 실제 G: 자료에 검증 쓰기를 하지 않는다.
- UI가 숨겨져도 runtime과 알림은 동작해야 한다. eframe 0.31의 숨겨진 창 복귀에는 `desktop.rs`의 Win32 ShowWindowAsync가 필요하다. repaint 요청만으로 대체하면 GUI smoke가 시간 초과로 실패한다.
- 설정/작업은 행 단위 저장, UI 이력은 SQLite 50행 페이지다. 기존 전체 이력 재기록으로 되돌리지 않는다.
- 수동 보관은 preview ID 목록과 실행 시 계획을 비교한다. 고정/조상 보호 및 v1/외부 자료 보존을 유지한다.
- 복원 경로는 존재하는 상위 폴더를 canonicalize한 뒤 검증한다. `..`/슬래시·UNC 접두사와 경로 요소 경계 처리를 유지한다.
- 우선 남은 작업: 전용 Windows VM의 설치/제거/업데이트/자동 실행/재로그인, 실제 과거 프로필·압축 세트의 독립 복원, journal/orphan 및 격리 중 부분 실패 복구, 대용량·저용량·분리 디스크·DPI·접근성 검증. 미실행 시나리오를 통과 표시하지 않는다.

## 아래는 Electron 1.0 인계 기록

현재는 로컬 백업 1.0 구현과 수정 검증을 마친 코드다. 기능과 검증 범위는 README, FEATURE_MATRIX, VERIFICATION을 먼저 읽는다. 수정 전 독립 검증은 REVIEW-1.0.0이며 현재 상태로 오해하지 않는다. 최초 Cobian 전체 요구는 COBIAN-ROADMAP에 보존되어 있다.

## 이번 변경

- 스트림 충돌의 unhandled error를 파일 핸들 기반 복사로 수정하고 저장 바이트를 sync 후 재읽기 검증한다.
- 새/빈 폴더 복원, 정션 및 잘못된 매니페스트 경계 검사, ZIP entry 사전 검사, Worker 복원/취소를 연결했다.
- SQLite FK를 이전해 작업 삭제와 고아 이력의 JSON 이전을 지원한다.
- Full 세대·기간·Pin·조상 보호를 실제 보관 화면과 수동/자동 격리에 연결했다.
- 고급 필터 및 pre/post/failure/finally 이벤트를 편집 UI와 실행 엔진에 연결했다. Dummy도 동일 이벤트를 실행한다.
- 빈 폴더와 파일/폴더 수정 시각을 지원한다.
- 비밀번호 모듈은 예측 가능한 AES 키/메모리 Map을 제거하고 CurrentUser DPAPI 영속 저장으로 교체했다. 앱 암호화 기능은 아직 없다.
- VSS의 가짜 성공을 제거했다. R07은 이제 “미지원 기능이 명확히 실패”하는 계약을 검사한다. VSS 완성으로 보고하면 안 된다.

## 검증 규칙

```powershell
npm run check
npm run smoke:electron
npm run dist:win
npm run smoke:packaged
```

기존 tests와 tests/review의 회귀 검사를 모두 실행한다. archive-safety와 release 테스트가 실제 파일 경계·압축·이벤트·취소·격리/복원을 다룬다. packaged 검사는 개발 Electron이 아닌 배포 EveryBackup.exe에서 app.isPackaged=true를 확인한다. OS 시작 프로그램은 격리 검사에서 변경하지 않으므로 실제 로그인 검증은 별도다.

## 남은 우선순위

1. 전용 Windows VM에서 설치/업그레이드/제거/시작 프로그램/재로그인, 4GB+ 파일, UNC, 다중 DPI, 저용량·권한·강제 종료 검증을 수행한다. 이 환경에서 실행하지 않은 시나리오를 통과 표시하지 않는다.
2. 영속 큐·재시도·orphan reconciliation·10만 파일 성능, DB 이력 페이지 처리, 저장소 오프라인 복구를 구현한다. mtime 캐시로 백업 정확성을 몰래 낮추지 않는다.
3. 격리 유예 후 영구 정리가 필요하면 실제 소유권·조상 보호·오프라인 오판·부분 실패 복구를 포함한 별도 계획/확인/감사 이력을 설계한다. 앱은 현재 영구 삭제를 호출하지 않는다.
4. native 서비스 호스트·SID 인증 파이프·VSS requester 및 writers·계정별 자격 증명을 설계한다. sc.exe 어댑터나 파이프 이름 상수를 서비스 완성으로 표시하지 않는다.
5. 다중 목적지와 목적지별 기준점, FTP/FTPS/SFTP, 암호화·분할, 파일별 선택 복원, 작업 가져오기/내보내기, SMTP, 서명/업데이트를 구현한다. 사용자에게 제공할 화면·API·저장·실행·오류·검증을 함께 연결한다.

원본과 이전 성공 세트는 불변이다. 미래 기능을 테스트 통과 수에 섞어 완료로 보고하지 않는다. 로컬 1.0과 Cobian 전체 기능의 완료 상태는 별개다.
