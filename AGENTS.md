# 에브리백업 개발 규칙

이 프로젝트의 장기 목표는 Electron Windows 앱 “에브리백업”을 Cobian 수준의 파일 백업 제품으로 완성하는 것이다. 현재 릴리스는 로컬 백업 1.0이며 미지원 기능은 FEATURE_MATRIX에 구분한다. 먼저 README와 docs/ARCHITECTURE.md, FEATURE_MATRIX.md, AI_HANDOFF.md, VERIFICATION.md를 읽는다.

2026-11-07 사용자 요청으로 Rust 네이티브 전환을 진행한다. 활성 Rust 소스는 `native/`, 기존 Electron 소스는 호환 비교용 `src/`다. 현재 전환 범위와 미이전 기능은 `docs/RUST-MIGRATION.md`를 먼저 읽는다. `npm run check`는 Rust 검사이며 GUI 검사는 `npm run smoke:native`다. 기존 Electron을 수정하는 경우 `npm run legacy:check` 및 `npm run legacy:smoke:electron`을 별도로 수행한다. 원본/기존 성공 세트 보존과 테스트 격리 규칙은 두 구현에 동일하게 적용한다.

## 구현 경계

- Renderer는 파일 시스템/프로세스/자격 증명에 직접 접근하지 않는다. 보안 preload API와 검증된 IPC를 거친다.
- domain/engine은 Electron UI에 의존하지 않는다. 향후 headless Windows 서비스에서도 실행 가능하게 유지한다.
- runtime 입력은 Zod 또는 동등한 스키마로 검증한다. 타입 단언만으로 신뢰하지 않는다.
- 미구현 기능은 실패/비활성/로드맵으로 표시한다. setTimeout으로 성공을 흉내 내지 않는다.
- 사용자 설정·이력·매니페스트는 버전 관리하고 기존 데이터를 읽는 migration을 제공한다.

## 백업 정확성

- Full=모든 대상. Incremental=직전 성공 데이터 백업. Differential=마지막 성공 Full. Dummy=파일 없는 이벤트.
- 실패·취소·중단·Dummy를 파일 기준점이나 주기 Full 성공 카운트에 포함하지 않는다.
- parentId 혼합 체인과 삭제 tombstone을 보존한다. 보관 삭제는 살아 있는 모든 복원 지점의 ancestor를 보호한다.
- 원본을 수정하지 않는다. 기존 성공 세트를 덮어쓰지 않는다. 신규 staging + 검증 + commit 방식으로 확장한다.
- 다중 저장소는 저장소별 성공·실패·기준점이 있어야 한다.
- 경로는 canonical path와 경계로 검증한다. 문자열 startsWith만으로 포함 여부를 판단하지 않는다.
- secret 평문을 DB/로그/내보내기/명령줄에 넣지 않는다. 외부 프로세스는 shell:false와 args 배열을 사용한다.

## 검증과 인수인계

- `npm run check`를 통과시킨다. IPC/Worker/빌드 변경이면 `npm run smoke:electron`도 실행한다.
- 파일 작업 테스트는 `.test-data` 하위의 격리 폴더를 생성한다. 재귀 삭제 전 절대 경로가 해당 테스트 루트 내부인지 확인한다.
- 실사용 백업/자동 실행/서비스 설정에 테스트 쓰기를 하지 않는다. OS 설치·서비스·재부팅은 전용 VM에서 검증한다.
- UI 전용 단순 수정에는 구현을 복제하는 테스트를 추가하지 않는다. 백업/복원/삭제 변경은 데이터 무결성 테스트가 필수다.
- 완료 시 FEATURE_MATRIX와 VERIFICATION을 실제 코드·결과에 맞게 갱신한다. 통과하지 않은 것을 통과로 보고하지 않는다.
- 사용자 문서/UI는 한국어, 코드 식별자는 영어. 구조를 갈아엎기보다 기존 모듈 경계를 확장한다.
