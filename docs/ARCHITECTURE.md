# 에브리백업 로컬 1.0 설계

> **Rust 전환(2026-11-07):** 활성 구현은 `native/`이며 새 구조는 [RUST-MIGRATION.md](RUST-MIGRATION.md)를 따른다. 아래 Electron 구조는 호환 비교용 보존 기록이다. Rust는 `ui/main → store/runtime → engine/schedule/retention` 경계로 구성하고 Windows 트레이는 `desktop.rs`에서 분리한다. 백업 엔진은 egui/eframe에 의존하지 않는다.

갱신: 2026-09-11. 실제 구현을 설명한다. 최초의 Cobian 전체 목표와 서비스/원격 확장 설계는 [Foundation 설계 원문](ARCHITECTURE-FOUNDATION.md), [장기 로드맵](COBIAN-ROADMAP.md)에 보존했다. 원문의 “현재”는 초기 개발 시점이며 최신 기능 표시는 [FEATURE_MATRIX.md](FEATURE_MATRIX.md)를 따른다.

## 실행 구조

```mermaid
flowchart LR
  UI[한국어 React UI] --> Preload[Sandbox Preload / 허용 API]
  Preload --> Main[IPC 검증 / 트레이 / 로그인 자동 실행]
  Main --> Coordinator[백업·복원·보관 실행 관리]
  Coordinator --> DB[SQLite WAL / FULL synchronous]
  Coordinator --> Worker[독립 Worker / 백업·복원·취소]
  Worker --> Planner[Full·Incremental·Differential 계획]
  Worker --> FS[파일 핸들 복사 / flush / 재읽기 해시]
  Worker --> Archive[외부 7-Zip / entry 검사]
  Worker --> Events[pre·post·failure·finally 이벤트]
  Coordinator --> Retention[보관 계획 / Pin / 격리]
```

앱과 트레이가 끝나면 예약 실행도 끝난다. Windows 서비스/Session 0 호스트는 없다. Renderer는 Node나 파일 시스템에 접근하지 않는다. Main은 송신 창·프레임·URL 및 Zod 입력을 검사한다. Worker에는 파일 실행을 맡기고 Main은 UI/상태 저장을 담당한다.

## 백업 의미와 커밋

| 타입 | 기준점 | 복원 |
|---|---|---|
| Full | 없음 | 전체 파일/폴더 스냅샷 |
| Incremental | 직전 성공한 활성 데이터 세트 | parentId를 따라 Full까지 |
| Differential | 마지막 성공 Full | Full + 해당 Differential |
| Dummy | 없음 | 파일 없이 이벤트와 이력만 |

첫 증분/차등, 설정 fingerprint 변경, 수동 강제 Full, fullEvery 주기는 새 Full을 만든다. 실패·취소·중단·Dummy·격리된 세트는 다음 기준점에서 제외한다. F → I → D → I의 마지막 복원 경로는 F → D → I다. 삭제 tombstone과 각 시점의 전체 파일 목록을 보존한다.

실행 전 이벤트 → 경로/권한/공간 검사 → 파일 해시 스캔 → 계획 → 신규 staging → 독점 파일 생성 → 청크 복사 → 파일 sync → 같은 파일 핸들로 저장 바이트 재읽기/해시 비교 → durable 매니페스트 → 선택 압축 및 7z t → 성공 후 이벤트 → 취소 확인 → 폴더 rename → 상태 저장 순서다. 실패/마무리 이벤트는 별도 단계에서 실행한다. 이벤트 오류를 무시하도록 설정한 경우 결과 메시지에 경고를 남긴다.

새 파일 생성에 성공한 호출만 실패 시 그 파일을 정리한다. 기존 대상 파일과 충돌하면 catch 가능한 오류로 종료한다. 파일 전체를 메모리에 올리지 않는다. 해시 캐시의 메타데이터만으로 변경을 놓치지 않도록 현재 엔진은 항상 파일 내용을 검사한다.

강제 종료 때 running은 interrupted로 전환한다. 폴더 rename 직후 DB 기록 전에 전원이 끊긴 세트는 자동 성공으로 채택하지 않는다. fsync는 하드웨어 전원 장애 내구성 전체를 보증하지 않으며, orphan 자동 채택과 하드웨어 fault injection은 후속 검증 범위다.

## 매니페스트와 저장소

매니페스트는 v1을 유지하며 선택적 `directories[]`를 확장했다. 기존 v1 읽기를 지원한다.

- `runId`, `taskId`, `type`, `fingerprint`, `createdAt`, `baseFullId`, `parentId`
- `files[]`: key/source/relativePath/size/mtimeMs/sha256
- `directories[]?`: key/mtimeMs; 빈 폴더와 폴더 수정 시각
- `copied[]`, `deleted[]`, `format`

원본별 `s000`, `s001` 네임스페이스를 사용한다. 절대 원본 경로는 매니페스트에 포함되며 백업 암호화는 지원하지 않는다.

SQLite 스키마 v2의 `runs`는 현재 `tasks` 행을 외래 키로 요구하지 않는다. 작업 삭제 후에도 과거 백업 이름과 이력·복원 위치를 유지하기 위해서다. v1의 cascading FK는 트랜잭션으로 제거하며 기존 행을 보존한다. JSON 이전은 원본 `.bak`를 먼저 보존하고, SQLite가 이미 소유한 프로필은 오래된 JSON으로 다시 초기화하지 않는다.

Pin과 `storageState`(active/quarantined/purged)는 실행 이력 JSON에 영속 저장한다. `file_cache`, `retention_pins` 보조 테이블은 기존 호환을 위해 남아 있으나 현재 엔진의 캐시/고정 구현 경로는 아니다.

## 복원 및 경계

복원 요청도 Coordinator의 실행 잠금을 획득하고 Worker에서 수행한다. 취소/종료는 같은 관리 경로를 사용한다. 매니페스트의 작업·기준 Full·부모 관계, 누락·순환, 경로 중복·파일/폴더 충돌을 검사한다.

대상은 새 폴더나 빈 폴더여야 한다. 링크·정션을 포함한 실제 경로, 원본/백업과의 겹침을 검사한다. payload는 자체 staging으로 복원하고 대상 내용을 재읽어 검증한 뒤 적용한다. 실패한 복원은 성공으로 표시하지 않는다. 대상 사용자 파일을 덮어쓰거나 tombstone으로 삭제하지 않는다.

ZIP/7z는 해제 전에 entry 목록을 읽고 절대 경로·상위 이탈·ADS·장치 이름·링크·예상치 않은 payload를 거부한다. 해제 후 실제 파일 종류도 재검사한다. 신뢰하는 일반 사용자 폴더를 대상으로 하며 악의적인 상위 권한 프로세스와의 경로 교체 경쟁 완전 방어는 native handle 계층의 후속 과제다.

## 보관

작업별 Full 세대·기간·Pin과 모든 필수 조상을 계산한다. 불완전한 그래프에서는 정리를 중단한다. 실행 전 전체 삭제 후보의 소유 루트, 작업/실행 ID, 실제 매니페스트를 검사한다.

앱은 격리만 실행한다. 수동 계획의 token은 설정·이력·매니페스트가 변경되면 무효화된다. 자동 격리는 작업 설정에서 선택하며 기본 꺼짐이다. 격리 후 DB 경로를 갱신하고, 부분 이동/재시작 시 알려진 격리 경로를 재연결한다. 격리 세트도 복원할 수 있다. 유예 후 영구 삭제나 공간 상한 자동 정리는 제공하지 않는다.

## 플랫폼 및 배포

로그인 자동 실행은 설치된 EXE의 Windows API로 관리하고 설정 저장 실패 시 이전 의도로 되돌린다. 테스트 프로필은 실사용 설정/시작 프로그램 등록과 분리한다.

VSS는 미지원으로 응답하며 live 경로를 스냅샷으로 반환하지 않는다. DPAPI CurrentUser 영속 모듈은 별도로 검증했지만 앱의 비밀번호/암호화 기능에 연결하지 않았다. NSIS x64 산출물과 실제 packaged EXE를 구분해 검사한다. 설치·업그레이드·제거·재로그인 검증 및 서명은 별도 항목이다.
