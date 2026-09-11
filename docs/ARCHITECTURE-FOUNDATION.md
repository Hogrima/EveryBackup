# 에브리백업 큰 틀 설계

> 초기 Foundation 설계의 보존본이다. 현재 구현 상태는 ARCHITECTURE.md와 FEATURE_MATRIX.md를 따른다.

작성: 2026-09-11 · 버전: 0.1 · 상태: 실행 가능한 Foundation + 후속 구현 설계

## 1. 제품 정의

Windows 10/11 x64를 우선 대상으로 하는 한국어 로컬 파일 백업 프로그램. Electron 데스크톱 UI와 백그라운드 엔진을 분리하고, Cobian의 작업 중심 사용 방식을 현대적인 구조로 구현한다. Windows 10의 지원 가능한 정확한 빌드와 선택한 Electron의 지원 범위는 배포 단계에서 다시 검증한다.

“모든 기능”의 기준은 막연한 완성이 아니라 [기능 추적표](FEATURE_MATRIX.md)의 항목별 수락 테스트다. Cobian Backup 11과 Reflector는 서로 다른 제품·버전이므로 기능을 합쳐 목표를 정하고 버전 차이를 명시한다. 코드를 복제하거나 Cobian 파일 형식 호환을 가정하지 않는다.

포함할 최종 영역: 작업/그룹, 네 백업 타입, 일정, 필터, 압축/암호화, 보관, 복원, 이벤트, 여러 저장소, 로그/메일, 서비스/VSS, 일반 Windows 설치와 자동 실행. 디스크 이미지, 파티션 복제, 부팅 복구 미디어는 별도 제품 범위다.

## 2. Cobian에서 이해한 핵심

Cobian의 UI와 실제 엔진은 분리되어 있으며 엔진은 애플리케이션 또는 서비스로 실행한다. 네 타입 중 Dummy는 파일 복사 없이 이벤트를 예약하는 용도다. 이 분리 원칙을 따른다. [공식 UI 설명](https://www.cobiansoft.com/crHelp/ui.html), [공식 소개](https://www.cobiansoft.com/crHelp/what_is.html)

Cobian의 전통적인 변경 감지는 archive 속성을 활용한다. 에브리백업은 작업마다 독립된 매니페스트와 해시를 사용한다. 서로 다른 작업이 같은 파일의 archive bit를 지워서 영향을 주는 구조를 피하고, 압축과 여러 저장소로 확장할 때도 동일한 기준을 사용하기 위한 설계 결정이다. 소스 NTFS archive 속성은 현재 변경하지 않는다. [공식 작업 설명](https://www.cobiansoft.com/crHelp/tasks.html)

## 3. 현재 실행 구조와 목표 구조

```mermaid
flowchart LR
    UI[React Renderer\n작업 · 스케줄 · 이력 · 설정] --> Bridge[Sandbox Preload\n허용된 타입별 API]
    Bridge --> Main[Electron Main\nIPC 검증 · 트레이 · 자동 실행]
    Main --> Coordinator[Coordinator\n스케줄 · 실행 직렬화]
    Coordinator --> Repo[Repository\n현재 JSON / 목표 SQLite WAL]
    Coordinator --> Worker[Node Worker\n검사 · 계획 · 복사 · 검증 · 커밋]
    Worker --> Planner[순수 Planner\nFull / Incremental / Differential]
    Worker --> FS[로컬 파일 Adapter]
    Worker --> Archive[7-Zip Adapter\nZIP / 7z]
    Worker -. P3 .-> VSS[VSS Native Helper]
    Coordinator -. P3 .-> Service[Windows Service Host]
    Worker -. P4 .-> Remote[FTP / FTPS / SFTP]
```

현재 Worker는 Main 프로세스가 시작하는 Node worker thread다. UI는 Worker와 파일 시스템에 직접 접근하지 않는다. 엔진 도메인은 Electron을 import하지 않으므로 나중에 별도 headless 프로세스/서비스로 이동할 수 있다. 현재 Main이 종료되면 스케줄러도 종료된다. 트레이는 서비스가 아니다.

최종 서비스는 .NET Worker Service 또는 작은 native 서비스 호스트 + 고정된 Node 엔진 런타임으로 구현한다. Node worker thread를 곧바로 Windows SCM 서비스로 등록하지 않는다. 서비스와 UI 사이에는 SID/ACL로 보호된 named pipe RPC를 둔다. 서비스가 저장소의 유일한 writer가 되는 실행 모드 전환이 필요하다.

## 4. 모듈 책임

| 경로 | 책임 / 확장 지점 |
|---|---|
| `src/shared/schema.ts` | 런타임 검증 가능한 작업·스케줄·실행·매니페스트 스키마 |
| `src/shared/api.ts` | UI가 사용할 수 있는 제한된 API 계약 |
| `src/domain/planner.ts` | 백업 타입 결정, 기준점 선택, 복사·삭제 목록 생성 |
| `src/domain/schedule.ts` | 현재 PC 로컬 시간 기준 다음 예약 시각 계산 |
| `src/domain/ports.ts` | VSS, 서비스, 자격 증명, 전송, 이벤트의 후속 인터페이스 |
| `src/engine/filesystem.ts` | 경로 검증, glob 필터, 재귀 스캔, 파일 해시 |
| `src/engine/backup.ts` | 매니페스트 로드, 계획, staging, 복사, 검증, 커밋 |
| `src/engine/archive.ts` | 별도 7-Zip 프로세스 호출·종료 코드 확인·아카이브 검사 |
| `src/engine/worker.ts` | Worker 진입점, 진행률·결과·취소 프로토콜 |
| `src/main/coordinator.ts` | 스케줄 tick, 단일 실행, 상태 반영 |
| `src/main/store.ts` | 현재 단일 writer JSON 저장소 |
| `src/main/index.ts` | 앱 수명, tray, 보안 설정, IPC, OS 연동 |
| `src/renderer/src` | 한국어 UI, 작업 편집기, 브라우저 미리보기 |
| `electron-builder.yml` | NSIS 설치 프로그램 구성 |

후속 계층은 기존 경계에 연결한다. Renderer 안에 Node/fs/child_process를 추가하거나 UI 파일 안에서 스케줄을 실행하지 않는다.

## 5. 백업 타입의 정확한 의미

| 타입 | 비교 기준 | 이번에 저장할 데이터 | 선택한 시점 복원에 필요한 것 |
|---|---|---|---|
| Full | 없음 | 필터를 통과한 모든 파일 | 해당 Full 세트 |
| Incremental | 직전 성공 데이터 백업의 전체 스냅샷 | 이후 추가·변경 파일 + 삭제 기록 | parentId를 따라 Full까지 이어진 체인 |
| Differential | 마지막 성공 Full의 전체 스냅샷 | Full 이후 추가·변경 파일 + 삭제 기록 | 해당 Full + 선택한 Differential |
| Dummy | 없음 | 파일/매니페스트 없음, 이벤트 결과 | 복원 대상 없음 |

예: F1(A1,B1) → I2(A2) → D3(A2,B2) → I4(B3). D3의 부모는 F1이다. I4의 부모는 D3이므로 I4 복원은 **F1 → D3 → I4**다. I2를 사이에 다시 끼워 넣지 않는다. 현재 앱은 타입을 바꿀 수 있으므로 혼합 체인을 반드시 지원하는 모델이다.

규칙:

1. 성공 Full/직전 성공 기준점이 없으면 증분·차등도 Full로 승격한다.
2. 원본 목록/순서, 저장 위치, 필터, 재귀 옵션, 압축 설정 fingerprint가 달라지면 Full을 만든다. 이름·그룹 변경은 데이터 구성을 바꾸지 않는다.
3. 실패·취소·중단·Dummy는 데이터 기준점이 아니다. 실패한 실행은 주기 Full 카운터에서도 제외한다.
4. `fullEvery=N`은 마지막 Full 이후 N회째 데이터 백업 시도를 Full로 만든다. 앞선 성공만 센다. N=3이면 F, I, I, F; N=0이면 주기 전환 없음. 새 작업의 첫 실행은 별도로 F다.
5. 소스 파일을 모두 스캔하여 SHA-256을 계산하고 내용 해시 또는 수정 시간이 달라지면 복사한다. 현재는 NTFS archive 속성이나 mtime 단독 추정에 의존하지 않는다.
6. 변경 0건도 성공 매니페스트를 남긴다. 삭제 기록만 있는 백업도 유효하다. 과거 데이터는 삭제하지 않는다.
7. 저장소·매니페스트가 유실되면 숨겨서 이어가지 않고 실패한다. 사용자가 강제 Full로 기준점을 재생성할 수 있다.

## 6. 데이터 모델과 디스크 포맷

`BackupTask`는 불변 UUID, 표시 이름/그룹, 활성 여부, type, sources, destination, recursive, excludes, compression, schedule, fullEvery, dummyMessage, 생성·수정 시각으로 구성한다. 현재 원본은 여러 개, 저장 위치는 하나다.

`BackupRun`은 요청 타입과 실제 타입, 시작/종료 시각, status, 파일 수/복사량, 메시지, 매니페스트 위치를 저장한다. UI의 성공 횟수/복사량은 성공 실행만 합산한다. 표시 복사량은 압축 후 디스크 사용량과 다르다.

`Manifest v1`:

```text
version, runId, taskId, type, fingerprint, createdAt
baseFullId       # 해당 체인의 Full. Full 자신일 때 runId
parentId         # Full=null, Differential=Full, Incremental=직전 성공
files[]          # 이 시점의 전체 목록: key/source/relativePath/size/mtimeMs/sha256
copied[]         # 이번 payload에 들어 있는 파일 키
deleted[]        # 비교 기준에는 있으나 현재 없는 파일 키
format           # none | zip | 7z
```

원본별 s000/s001 namespace로 동명 파일 충돌을 막는다. 현재 매니페스트에는 원본 절대 경로가 포함되어 있다. 암호화 구현 시 파일명·경로를 외부 평문 매니페스트로 노출할 것인지 정책을 먼저 결정하고 포맷을 버전업한다.

최종 SQLite 테이블: `schema_migrations`, `tasks`, `task_sources`, `task_destinations`, `schedules`, `runs`, `destination_runs`, `manifests`, `file_entries`, `run_events`, `retention_pins`, `secret_references`, `settings`, `leases`. 키는 UUID, 시간은 UTC ISO 또는 epoch. 비밀번호 평문 저장 금지. JSON v1→SQLite 마이그레이션은 원본 보존·재시도 가능해야 한다.

매니페스트는 DB 없이도 복원할 수 있는 독립 정보여야 한다. DB만 유일한 복원 근거로 만들지 않는다.

## 7. 실행 트랜잭션과 오류

현재 흐름:

```text
IPC 검증 → 실행 잠금 → running 이력 저장 (+예약 슬롯 선점)
→ Worker → 경로 검증 → 전체 스캔/해시 → 기준점/계획
→ 새로운 .staging-UUID 생성 → EXCL 복사 → 복사 SHA-256 검사
→ 매니페스트 기록 → 선택 시 압축 → 7z t → 임시 data 제거
→ 같은 저장소 내 staging rename → succeeded 이력 저장
```

압축 후에도 매니페스트는 외부와 아카이브 내부에 존재한다. 압축 프로세스는 `shell:false`, `windowsHide:true`, 배열 인자를 사용하며 종료 1(warning)도 실패로 본다. 비밀번호는 아직 지원하지 않는다.

취소는 AbortSignal로 전달하고, 큰 단일 파일의 `copyFile`은 중간 중단되지 않을 수 있다. 현재는 복사 완료/검증 전후에 취소가 반영된다. 실패 staging은 자동 삭제하지 않는다. 성공한 과거 세트를 보존하고, 앱 재시작 시 running은 interrupted로 바꾼다.

P1에서 해결할 crash window: 디렉터리 rename 직후 DB/state 성공 기록 전에 죽으면 완성된 세트가 orphan으로 남는다. 현재는 이를 기준점으로 쓰지 않아 잘못된 성공은 막지만 자동 재수집은 없다. 최종 설계는 prepare → payload durable → commit marker → DB commit → 재시작 reconciliation 상태 기계와 fsync 정책을 갖춘다. 최종 폴더의 유효한 매니페스트와 해시를 확인한 뒤 채택하거나 격리하고, 단순 디렉터리 존재만으로 성공을 선언하지 않는다.

권한 오류, 읽는 중 변경, 7-Zip 실패, 저장 공간 부족 등은 실행 실패다. 경고만 남기고 일부 파일을 빠뜨린 세트를 완전 성공으로 기록하지 않는다. 후속 부분 성공 정책은 저장 위치별 상태를 만들고 별도 UI로 표시해야 한다.

## 8. 경로·파일 안전 조건

현재: 절대 경로와 기존 destination 디렉터리, realpath 기반 상호 포함·중복 원본 거부, 소스 symlink/junction 거부, 신규 staging, 소스 비변경, 백업 세트 덮어쓰기 금지. glob에 걸린 경로는 의도적으로 제외할 수 있다.

한계: Node 경로 문자열 검사만으로 hostile 프로세스의 reparse-point 교체 경쟁을 완전히 차단할 수 없다. 현재 백업 저장 위치의 ACL을 신뢰하는 로컬 사용자 범위다. 서비스/상위 권한 모드 전에 native handle 기반 open/no-follow, 파일 ID와 volume ID 확인, UNC canonicalization, reparse tag 종류별 정책을 추가한다. `..`, NT device path, ADS, reserved device name, Unicode·대소문자 충돌, ZIP Slip은 복원 때도 차단한다.

현재 빈 폴더, ACL, owner, ADS, EFS, hardlink 관계, sparse 속성, 모든 시간 메타데이터의 원형 보존은 없다. 이를 “완전 NTFS 백업”으로 표시하지 않는다. 열려 있는 데이터베이스의 시점 일관성은 VSS와 application writer 절차가 필요하다. [Microsoft VSS 개요](https://learn.microsoft.com/en-us/windows/win32/vss/volume-shadow-copy-service-portal)

## 9. 스케줄과 실행 정책

현재 15초마다 due 작업을 확인하고 한 번에 한 작업만 실행한다. 빠른 작업이라도 초 단위 정밀 실행 SLA는 제공하지 않는다. busy 작업이 끝날 때까지 다른 작업의 예약 시각은 유지된다. 예약 대상은 nextRunAt 순으로 선택한다.

수동, once(미래 시각), interval(분), daily, weekly(복수 요일), monthly(day), yearly(month/day)를 지원한다. 31일이 없는 달은 건너뛰고 2/29는 다음 윤년으로 간다. 현재 PC 로컬 시간대, 없는 DST 시각은 JS Date의 앞으로 이동 규칙, 반복 시각은 하루 한 번이다. 사용자 지정 IANA 시간대·DST 정책 선택은 P1 확장이다.

놓친 예약은 작업별 한 번으로 합친다. 실행 전 상태에 다음 시각과 running을 함께 기록한다. 실패해도 같은 예약을 무한 반복하지 않는다. 즉시 재시도/지수 백오프/작업 우선순위는 후속이다. manual 실행은 예약 시각을 변경하지 않는다.

앱 종료·로그아웃·절전·전원 꺼짐 중에는 실행할 수 없다. 절전 복귀는 다음 tick에서 처리된다. “종료한 PC가 스스로 켜짐”을 약속하지 않는다. 서비스, 작업 스케줄러 wake timer, AC 전원/유휴/배터리/네트워크 조건은 별도 능력이다.

## 10. 복원과 보관 정책의 설계

현재 UI는 복원 절차를 안내한다. 자동 복원/보관 삭제 코드는 없다.

최종 복원: 세트 스캔 → 매니페스트 버전/UUID/체인/해시 검증 → 선택 시점과 파일 범위 선택 → 신규 복원 폴더 계획 → Full부터 parent 순서로 적용 → tombstone 처리 → 최종 스냅샷 해시 비교 → 결과 보고. 기존 위치에 복원할 때는 충돌 정책(건너뜀/새 이름/명시적 덮어쓰기)과 미리보기가 필요하다. 자동으로 원본 삭제를 포함시키지 않는다.

보관은 개별 파일 날짜 정리 작업이 아니라 참조 그래프의 garbage collection이다. 최근 Full N세대, 기간, 저장 공간 한도, pinned 세트 및 후손/조상 참조를 함께 계산한다. 최신 성공 체인과 pin을 보호한다. 선택된 세트의 의존성이 하나라도 남으면 조상은 지우지 않는다. Differential의 중간본이 Incremental의 부모라면 이를 독립적으로 지울 수 없다. 별도 quarantine 이동 → 검증 → 유예 후 실제 삭제로 설계한다. 미완료 세트와 정상 세트 정리는 별도 명령이다.

## 11. 압축·네트워크·이벤트 확장

현재 archive는 실행당 단일 아카이브이며 무압축도 실행별 분리 세트다. 이후 원본별 archive, 파일별 archive, split volume, 압축 level/solid/thread, ZIP64, 암호화(AES-256 우선) capability를 명시한다. 형식이 지원하지 않는 암호화·헤더 암호화는 옵션을 비활성화한다. 기존 아카이브 갱신을 통해 증분 체인을 덮어쓰지 않는다. [7-Zip 공식 형식·기능](https://www.7-zip.org/)

전송 어댑터는 Local/UNC/FTP/FTPS/SFTP 별 capability, probe, list, read, staged write, commit, verify를 구현한다. 계정별 destination state와 parent가 필요하다. A 저장소 성공/B 실패 후에 B의 기준점까지 전진시키면 안 된다. 원격 atomic rename/해시 지원 여부를 감지하고 임시 업로드→완료 마커 방식을 사용한다. FTP 평문 여부를 UI에 명시하고 인증서·host key 검증을 끄지 않는다.

이벤트는 pre/post/failure/finally 단계로 나누고 executable+args 배열, timeout, exit code, 실패 시 중단 정책, cancellation, 허용 계정 범위를 정의한다. UI 문자열을 shell에 붙이지 않는다. 서비스 제어와 재부팅 이벤트는 별도 권한/명시적 설정을 요구한다. Dummy가 전체 이벤트 파이프라인을 재사용하도록 한다.

## 12. Electron 보안과 배포

contextIsolation/sandbox 사용, nodeIntegration 해제, contextBridge의 허용된 API만 공개, IPC sender/frame/URL 검증, 입력 zod 검사, custom protocol의 경로 검증, 새 창·탐색·웹 권한 제한을 적용했다. 원격 UI나 CDN 스크립트는 로드하지 않는다. [Electron 보안 권장사항](https://www.electronjs.org/docs/latest/tutorial/security)

자동 실행은 설치된 EXE의 `app.setLoginItemSettings`를 호출한다. 서비스와 구분하여 라벨링한다. 앱 실행 자체에는 관리자 권한을 요구하지 않는다. 서비스 설치 시에만 좁은 helper를 승격한다. NSIS 구성·서명·업데이트·제거 정책은 [Windows 배포 설계](WINDOWS_DISTRIBUTION.md)를 따른다.

## 13. 성능 및 출시 기준

현재 전체 파일 해시·메모리 배열·JSON 이력 저장은 큰 저장소에서 비효율적이다. P1에서 streamed scanner, bounded queues, SQLite batching, 진행률 throttling, metadata cache+필요시 hash, 파일 단위 재시도, 저장 공간 probe를 구현한다. 비용 절감 때문에 백업 정확성을 떨어뜨리는 mtime-only 비교로 몰래 바꾸지 않는다.

출시 전: 복원 검증, 전원 차단/앱 강제 종료, ENOSPC, 네트워크 단절, 권한 거부, long path/한글, 링크 경쟁, DST/시간대 변경, 대용량 10만+ 파일, 설치/업그레이드/제거/로그인 전 서비스, 백업 체인 보관 정책을 테스트한다. 구체적인 순서는 [AI 인수인계](AI_HANDOFF.md)를 따른다.
