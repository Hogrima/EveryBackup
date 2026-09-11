# 후속 AI 개발 지시서

> 초기 인수인계와 Cobian 전체 목표의 보존본이다. 이 문서의 “현재”는 Foundation 시점을 뜻한다. 최신 구현·잔여 범위는 AI_HANDOFF.md 및 FEATURE_MATRIX.md를 먼저 읽는다.

사용자 요구: 이름 **에브리백업**, Electron 기반 Windows 앱, Cobian 수준의 파일 백업 기능, 일반 설치 프로그램/자동 실행/예약 백업, Full·Incremental·Differential·Dummy가 핵심, ZIP·7z 옵션. 현재 작업은 큰 틀과 실제 기본 기능을 만든 단계이며, 본 문서를 받은 AI는 아래 순서로 세부를 완성한다.

## 먼저 읽을 것

1. 루트 `AGENTS.md`와 `README.md`.
2. `docs/ARCHITECTURE.md`: 특히 타입 의미, 매니페스트, 실패/커밋, 보관 의존성.
3. `docs/FEATURE_MATRIX.md`: 현 구현과 예정 항목을 혼동하지 말 것.
4. `docs/VERIFICATION.md`와 `docs/WINDOWS_DISTRIBUTION.md`.
5. `src/shared/schema.ts` → `src/domain/planner.ts` → `src/engine/backup.ts` → `src/main/coordinator.ts`.

## 현재 넘겨받는 코드

- React 한국어 대시보드, 작업 4단계 편집기, 스케줄/이력/설정/복원 안내/로드맵.
- main/preload/renderer 보안 경계, 타입별 IPC, Worker 엔진, 오류·취소·트레이·알림.
- 실제 로컬 무압축 Full/Incremental/Differential 및 Dummy 메시지 실행.
- ZIP/7z 외부 도구 어댑터. 파일 내용 해시 검사와 압축 `test` 단계.
- 7종 스케줄, JSON 상태 저장, 실행 실패/중단 이력, NSIS 구성과 앱 아이콘.
- 기본 단위/통합 테스트와 실제 Electron smoke 검사 도구.

브라우저 미리보기는 `api.ts`의 메모리 예시 데이터를 쓰며 절대 실제 백업을 하지 않는다. Electron의 시작 상태는 빈 작업 목록이다. 더미 미리보기 성공을 기능 테스트로 보고하지 말 것.

## P1 — 엔진 신뢰성과 저장 계층 (가장 먼저)

수정 위치: `src/main/store.ts`, `coordinator.ts`, `src/domain/schedule.ts`, `src/engine/*`, 새로운 `src/storage/*`, `tests/*`.

할 일:

- SQLite WAL Repository로 전환. JSON v1의 원본을 보존하는 migration/rollback, schema version, recovery journal 구현. 네이티브 모듈은 선택한 Electron ABI로 빌드해 packaged Worker에서 검증한다.
- `prepared → copying → verified → committed → succeeded` 상태 및 lease/heartbeat를 저장한다. 백업 폴더 commit 후 상태 저장 전 크래시의 orphan reconciliation을 구현한다.
- source/destination의 volume identity, 남은 공간, 쓰기 권한 사전 검사. 스캔/복사 경로의 TOCTOU를 서비스 단계까지 확장 가능한 인터페이스로 격리한다.
- 파일 단위 streaming, bounded queue, 큰 파일 취소, hash cache, progress throttling, 로그 회전. 수백 MB의 전체 상태를 매 파일마다 UI로 보내지 않는다.
- durable run queue, 우선순위, 동일 작업 실행 lease, 재시도/backoff, timezone/DST/misfire 설정. 앱 종료 시 새 실행 선점을 막고 진행 작업의 상태를 확정한다.
- 디렉터리/기본 시간 메타데이터도 기록하는 manifest v2를 설계하되 v1 읽기는 유지한다.

수락 기준: 디스크 부족·권한 오류·읽는 중 변경·종료 타이밍별 crash 테스트에서 원본과 이전 성공 세트가 온전함; 재시작 후 기준점이 잘못 전진하지 않음; 10만 파일 메모리 상한 측정; 취소 후 false success 없음; 스케줄 변경/비활성화/절전 복귀/clock jump 시 중복 실행 없음.

특히 현재 한계: 전체 파일 배열/해시 재계산, JSON 무한 이력, 큰 copyFile 중 취소 지연, staging 정리 없음, OS storage flush 전체 보장 없음, 저장 실패 후 coordinator의 후속 실행 중단 정책 부족. 첫 PR에서 범위를 정해 순차적으로 닫는다.

## P2 — 복원과 보관 정책

추가 위치: `src/domain/restore-plan.ts`, `retention-plan.ts`, `src/engine/restore.ts`, `retention.ts`, `src/renderer/src` 복원 마법사.

- 매니페스트를 외부 입력으로 검증한다. 버전, UUID, task ID, baseFullId, parent cycle, missing parent, duplicate/path collision 검증.
- parentId로 Full까지 경로를 역추적하고 순방향으로 적용한다. Incremental의 부모가 Differential일 수 있다.
- ZIP·7z 압축 해제 전 entry를 검사하여 절대 경로·`..`·symlink·ADS·NT device path를 차단하고, 격리 폴더에서 추출 후 다시 확인한다.
- 별도 새 폴더 복원 기본값, 명시적 충돌 정책, tombstone의 복원 루트 이탈 금지, 마지막 전체 snapshot hash 비교.
- 세대/기간/용량/pin 기반 retention planner를 순수 함수로 구현한다. 살아남는 복원 지점의 모든 참조 조상을 보호한다.
- 실제 삭제 전 계획 표시·quarantine·복구 유예·감사 이력을 추가한다. 초기 릴리스에서는 자동 삭제 기본값을 끈다.

수락 기준: F→I→I, F→D→D, F→I→D→I, 삭제→재생성, rename, empty delta, 압축/한글/0byte 파일 round trip의 해시 일치. 살아 있는 지점의 ancestor를 retention이 지우지 않는 property test. 손상/누락 세트에서 복원을 성공 처리하지 않음.

## P3 — Windows 서비스와 VSS

추가 위치: `native/EveryBackup.Service`, `native/EveryBackup.WindowsHelper`, `src/platform/windows/*`. `src/domain/ports.ts`를 구체화한다.

- .NET Worker Service 또는 검증된 native SCM 호스트 선정. Electron UI를 Session 0에서 실행하지 않는다.
- 서비스/UI 소유권 전환, 데이터 저장소 이동/ACL, 단일 엔진 writer, SID 인증 named pipe. localhost 무인증 HTTP 관리 포트 금지.
- 설치/시작/중지/업그레이드/제거/서비스 계정 변경 API와 좁은 elevation helper.
- VSS requester: 관련 volume의 일관된 snapshot set 생성, writers 상태 확인, 경로 변환, 취소/실패에서도 snapshot cleanup. application-consistent와 crash-consistent 결과를 구분한다.
- DPAPI/Credential Manager 기반 secret reference. 일반 사용자와 서비스 계정의 key scope가 다름을 테스트한다.
- NTFS ACL/ADS/owner/sparse/reparse point 처리, UNC·네트워크 인증, 배터리/유휴/깨우기 조건.

수락 기준: 로그인 전 Dummy/파일 백업이 실제 실행; UI 종료에도 지속; 사용자 미로그인 시 매핑 드라이브 대신 UNC 작동; 권한 없는 UI의 service RPC 거부; 서비스 업데이트 중 이력/기준점 유지; VSS orphan 없음.

## P4 — Cobian 기능 범위 확장

- 작업당 다중 저장소와 destination별 chain head/부분 성공을 구현. 일부 저장소 실패가 다른 저장소의 다음 증분을 오염시키면 안 된다.
- FTP/FTPS/SFTP upload/download, bandwidth limit, reconnect/retry, 인증서/host key trust 정책, remote commit.
- include/exclude, regex/size/date/attribute filter, 미리보기와 우선순위 정의.
- pre/post/failure/finally 이벤트, 외부 executable+args, timeout, 프로세스 종료 코드, 실패 시 중단, 서비스 제어. Dummy에도 동일 실행기를 적용.
- 그룹·우선순위·내보내기/가져오기, 상세 로그 검색/내보내기, SMTP TLS 보고서, 로그 회전.
- mirror는 원본 삭제 전파라는 별도 동작으로 표시하고, 격리/복구 설계와 수락 테스트 전까지 활성화하지 않는다.

수락 기준: 저장소 A 성공/B 실패→다음 실행 B 복원 가능; FTP 연결 중단, SFTP host key 변경, 인증 실패 등 오류가 사용자에게 드러남; secrets가 로그/내보내기에 없음; event timeout/cancel이 엔진을 고착시키지 않음.

## P5 — 압축·배포·제품 마감

- 라이선스·출처·버전·checksum을 기록한 7-Zip 배포 패키지, split/per-source/per-file archive, 암호화, 비밀번호 UX.
- 암호화 비밀번호를 평문 DB/로그/명령줄로 노출하지 않는 라이브러리/helper 경로를 선정. 7z CLI `-pPASSWORD`만 추가해서 끝내지 않는다.
- 코드 서명, NSIS 실제 설치/업데이트/제거, 서비스 rollback, 사용자 데이터/백업 보존.
- 채널별 서명된 업데이트/다운그레이드 호환 정책, 작업 실행 중 업데이트 금지 또는 drain.
- DPI 100/150/200%, 고대비, keyboard focus, accessibility, 최소 해상도, 오류/빈 상태/대용량 목록 UI.

수락 기준: 새 Windows VM에서 설치→작업 생성→압축 백업→재로그인 자동 실행→앱 업데이트→복원→제거까지 성공. 제거 후 백업 데이터 보존. 서명 검증 실패 업데이트 거부. 4GB+ ZIP64/7z 왕복 검사.

## 구현을 시작할 때 그대로 전달할 프롬프트

```text
프로젝트 이름은 에브리백업이다. Electron Windows 파일 백업 앱의 Foundation이 구현되어 있다.
AGENTS.md, README.md, docs/ARCHITECTURE.md, docs/FEATURE_MATRIX.md,
docs/AI_HANDOFF.md, docs/VERIFICATION.md를 먼저 읽어라.

새로 갈아엎지 말고 현재 모듈 경계와 백업 세트 호환성을 유지하라.
우선 P1 엔진 신뢰성과 저장 계층부터 구현하라. 다른 단계는 현재 기능을 완성한 것처럼
표시하지 말고 남은 목록을 문서에 유지하라. 구체 작업 범위가 지정되면 그 범위에 집중하라.

핵심 조건: Full=전체, Incremental=직전 성공 snapshot, Differential=마지막 성공 Full,
Dummy=파일 없는 이벤트. 실패/취소/중단은 기준점이 아니다. 혼합 parentId 체인을 보존하라.
원본과 기존 성공 백업을 변경하지 말고, 저장소별 부분 실패와 crash 시점의 커밋을 설계하라.
미구현 기능의 가짜 성공을 만들지 말고 실제 로컬 파일을 사용하는 테스트로 검증하라.

작업 완료 시 npm run check 및 필요한 Electron/Windows 검증을 수행하고,
FEATURE_MATRIX와 VERIFICATION에 실제 확인한 내용만 갱신하라.
변경 파일, 동작, 테스트 결과, 남은 제약을 한국어로 보고하라.
```

UI 문구와 docs는 한국어, 코드/타입/테이블 이름은 영어로 유지한다. 기능을 완성했다면 화면·API·오류·저장 포맷·테스트·문서가 함께 연결되어 있어야 한다.
