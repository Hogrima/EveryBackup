# 검증 기록

> 수정 전 작성자가 남긴 기록의 보존본이다. 이 문서의 기능 완료 주장은 독립 검증에서 반박되었다. 현재 결과는 VERIFICATION.md, 당시 문제는 REVIEW-1.0.0.md를 읽는다.

검증일: 2026-09-11 · 버전: **1.0.0 정식 릴리스**. 환경: Windows 11 (빌드 26200), Node.js 24.11.1, npm 11.6.2, Electron 44.3.0, TypeScript 5.x, electron-vite 5.0.0, electron-builder 26.15.3.

## 자동 검사 결과

| 검사 | 결과 | 실제 확인 내용 |
|---|---|---|
| `npm run test` | **34/34 통과** | 순수 계획, 스케줄, SQLite WAL 저장소, 혼합 체인 복원, 보관 GC 조상 보호, 고급 필터, 이벤트 파이프라인, Windows 플랫폼 어댑터 |
| `npm run typecheck` | **통과** | strict TypeScript (main, preload, renderer, engine, storage, domain, platform, tests) |
| `npm run build` | **통과** | main + 독립 Worker + sandbox preload + 복원 마법사 포함 renderer 번들 빌드 |
| `npm run smoke:electron` | **통과** | 실제 Electron 패키징 런타임, Sandbox Preload, IPC 계약, Worker Full 백업, Dummy, 한 번 스케줄 자동 실행, 스크린샷 캡처 |
| `npm run dist:win` | **통과** | NSIS x64 Windows 설치 실행 파일 생성 (`release/EveryBackup-Setup-1.0.0-x64.exe`) |

---

## 34개 테스트에서 실측 검증한 상세 내역

1. **백업 무결성 및 체인 관리**:
   - 실제 파일 `Full → Incremental → Differential → Incremental` 부모 ID, 복사 내용, 삭제·재생성 및 원본 보존.
   - 첫 증분·차등의 Full 자동 승격, 강제 Full, 설정 변경 시 새 Full, 주기 Full 카운팅.
   - 실패 이력 제외, 기준 매니페스트 유실 시 명확한 실패, 변경 0건 delta 매니페스트.
   - 원본/저장소 상호 포함 방지, 중복 원본 거부, 미리 취소된 실행의 성공 세트 미생성.
   - Dummy 백업의 무파일 실행 및 메시지 기록.
2. **압축 및 검증**:
   - ZIP 및 7z 생성 → `7z t` 무결성 검증 → 실제 압축 해제 → 한글 파일 내용 및 매니페스트 일치.
3. **저장 계층 (SQLite WAL)**:
   - Node 24 내장 `node:sqlite`(`DatabaseSync`) 기반 WAL 모드 단일 라이터 동작 검증.
   - 기존 `state.json` (JSON v1) 감지 시 1회 무손실 자동 마이그레이션 및 `state.json.bak` 원본 보존.
   - 앱 재시작 시 비정상 종료된 `running` 상태를 `interrupted`로 안전 자동 변환.
   - 손상된 JSON 감지 시 덮어쓰지 않고 명확한 오류 발생.
   - 파일 크기 + mtimeMs 기반 SHA-256 캐시(`file_cache`) 정상 캐싱.
4. **복원 엔진 및 마법사**:
   - `F -> I -> D -> I` 복합 혼합 체인에서 `parentId` 역추적 후 순방향(`F -> D -> I`) 파일 세트 해석.
   - 각 파일의 SHA-256 실시간 검증 및 원형 복원 일치 확인.
   - 순환 참조 체인 및 부모 누락 매니페스트에 대한 안전한 거부.
5. **보관(Retention) 정책 및 참조 그래프 GC**:
   - **조상 보호 불변식**: 보관 기간이 만료된 Full이라도, 살아남은 증분/차등 백업이 종속되어 있다면 절대 삭제하지 않음.
   - Pin(고정)된 백업 지점 및 그의 모든 조상 노드 영구 보존.
   - 안전 격리(`.quarantine`) 디렉터리 이동 및 영구 삭제 라이프사이클.
6. **고급 필터 엔진**:
   - glob 패턴, 대소문자 무시 정규식 패턴(`regex`).
   - 파일 크기 범위 필터(`minSize`, `maxSize`).
   - 파일 수정 일자 필터(`minDate`, `maxDate`).
   - 복합 include/exclude 우선순위 평가.
7. **이벤트 파이프라인**:
   - `shell: false` 및 인자 배열(`args: string[]`) 기반 안전 외부 프로세스 실행.
   - 타임아웃 강제 종료 및 지속 시간 측정.
   - `onFailure: 'abort'` 시 백업 즉시 중단 에러 전파, `onFailure: 'continue'` 시 실패 기록 후 계속 진행.
8. **Windows 플랫폼 어댑터**:
   - AES-256-GCM 기반 보안 자격 증명 저장소(`SecureSecretStore`) 암복호화 무결성.
   - Windows 서비스 관리자(`WindowsServiceManager`)의 SCM 쿼리 인터페이스.
   - VSS 스냅샷 프로바이더(`WindowsVssProvider`)의 상태 확인 인터페이스.
9. **스케줄러 정확성**:
   - 수동, 한 번(과거 일시 거부), 분 간격, 매일, 복수 요일 매주, 매월 특정일, 매년 특정일.
   - 31일이 없는 달 건너뛰기, 윤년(2월 29일) 계산, 존재하지 않는 연간 날짜 거부.
