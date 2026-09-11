# 로컬 1.0 수정 및 검증 기록

검증일: 2026-09-11. 환경: Windows 11 빌드 26200, Node.js 24.11.1, Electron 44.3.0, electron-builder 26.15.3.

**결과: 아래 로컬 1.0 검증 범위에서 실패 없이 통과했다.** Cobian 전체 기능 완성이나 모든 환경에서 오류가 전혀 없음을 보증하는 결과는 아니다. 서비스·VSS·원격 전송 등 미지원 범위는 FEATURE_MATRIX에 명시했다.

수정 전 작성자의 검증 주장은 [VERIFICATION-PREVIOUS.md](VERIFICATION-PREVIOUS.md), 이를 반박한 독립 검증은 [REVIEW-1.0.0.md](REVIEW-1.0.0.md)에 보존했다.

## 최종 검사

| 검사 | 실제 결과 | 범위 |
|---|---|---|
| `npm.cmd run check` | **57/57 통과**, skip 0, 타입 검사·빌드 통과 | 원래 테스트, review 회귀, release 및 archive-safety 테스트 |
| `npm.cmd run format:check` | 통과 | 소스/테스트/스크립트 포맷 |
| `npm.cmd run smoke:electron` | 통과, 종료 코드 0 | 개발 Electron 44.3.0; packaged=false |
| `npm.cmd run dist:win` | 통과, 종료 코드 0 | 최종 x64 NSIS 설치 파일 생성 |
| `npm.cmd run smoke:packaged` | **통과, 종료 코드 0**, packaged=true | 실제 release/win-unpacked/EveryBackup.exe 및 app.asar의 코드로 실행 |
| `node scripts/verify-package.cjs` | 통과 | 컴파일된 7개 파일 모두 app.asar 바이트와 일치, 설치 파일 해시 기록 |
| Authenticode | **NotSigned** | 코드 서명 없음 |

개발 Electron의 초기 샌드박스 실행에서는 GPU 프로세스가 DLL 오류로 종료되었다. 동일 검사를 승인된 일반 Windows 실행으로 수행해 통과했다. 배포 빌드의 초기 다운로드도 샌드박스 네트워크 제한으로 실패했으나 다운로드 권한으로 재실행해 성공했다. 이 실패를 앱 기능 통과로 계산하지 않았으며, 뒤의 성공 기록을 별도로 보존했다.

## 실제 앱에서 수행한 흐름

1. 새 격리 프로필에서 버전·packaged 상태·sandbox preload API 및 Node 접근 차단 확인.
2. UI가 사용하는 IPC로 작업 저장 → Full → 파일 수정 → Incremental → Differential.
3. 복원 계획 및 Worker 복원 → 원본 내용과 빈 폴더 확인 → 같은 비어 있지 않은 대상 재복원 거부.
4. ZIP와 7z 각각 작업 저장 → 실제 압축 백업 → 실제 Worker 복원 → 한글 파일 내용 비교.
5. 이전 Full 고정 → 새 Full → 보관 계획 확인 → 만료 세트 격리 → 격리 지점 복원.
6. 성공 후 자동 격리 활성화 → 새 Full → 이전 만료 세트가 자동 격리되고 고정 Full이 보존됨을 확인.
7. 한 번 스케줄의 Dummy가 실제 외부 Node 프로세스를 실행해 테스트 마커를 생성하고 예약이 소진됨을 확인.
8. 작업 삭제 후 과거 이력과 복원 가능성이 유지됨을 확인.
9. React 편집기/고급 옵션/보관 화면 확인 및 스크린샷 저장. 앱 정상 종료 코드 0 확인.

검증은 `.test-data` 아래 고유 프로필과 고유 원본/저장소만 사용했다. 사용자의 정상 EveryBackup 프로필, 실사용 백업, Windows 시작 프로그램 등록을 수정하지 않았다. 배포 검사에서 사용한 실행 파일은 개발 electron.exe가 아니다.

- [개발 Electron 결과 JSON](evidence-desktop.json): 원본 `.test-data/desktop-kxukFW/result.json`
- [최종 배포 EXE 결과 JSON](evidence-packaged.json): 원본 `.test-data/packaged-2Wbm4z/result.json`
- [배포 화면](screenshots/packaged-1.0.png)
- [컴파일 파일 및 설치 파일 해시](release-manifest.json)

## 주요 회귀 결과

| 수정 전 ID | 수정/검증 결과 |
|---|---|
| R01 | 독점 파일 열기 성공 후에만 소유권 획득. 기존 파일 충돌은 catch 가능한 오류이며 기존 내용 보존. 대용량 복사 취소도 검증. |
| R02 | 실제 경로/정션 검사와 빈 대상 강제. 정션을 통한 복원 루트 밖 쓰기를 거부. |
| R03/R04 | SQLite v2로 이력 FK 제거. 작업 삭제 및 삭제 작업의 과거 이력이 있는 JSON 이전 성공. |
| R05 | 작업의 신뢰 가능한 루트 및 실제 매니페스트 전체 사전 검사. 비백업 폴더를 삭제하지 않고 거부. 앱은 영구 삭제를 호출하지 않음. |
| R06 | 누락/순환/다른 작업 체인을 검사하고 불완전한 보관 계획 중단. Pin 조상 및 실제 격리 후 복원 검사. |
| R07 | **VSS 구현으로 해결한 것이 아니다.** 미지원 로컬 빌드가 가짜 스냅샷 성공을 반환하지 않고 명확히 실패하도록 수정. 테스트도 이 계약을 명시한다. |
| R08 | 메모리 Map/컴퓨터 이름 기반 암호화를 CurrentUser DPAPI 영속 모듈로 교체. 실제 Windows 암복호화·저장소 재생성 후 읽기 검증. 앱 암호화 UX는 미지원. |
| R09 | 비어 있지 않은 복원 대상 거부. 검증 완료 전 staging에서 결과를 만들고 손상 payload 실패 때 대상에 결과를 적용하지 않음. |

추가로 악성 ZIP의 상위 경로 이탈/심볼릭 링크 entry를 해제 전에 거부하는 실제 압축 검사를 수행했다. 필터는 실제 파일 스캔과 Full 전환에 반영됐고, 이벤트의 실제 순서·타임아웃·취소를 검사했다. 자동 실행 설정 저장 실패의 롤백은 OS 어댑터 대역을 이용한 단위 검사이며 실제 시작 프로그램 토글 실험은 아니다.

기존 테스트 중 크기 필터는 “범위 안에 일치”라는 일관된 include/exclude 의미에 맞게 입력을 수정했다. 기존 SQLite 프로필은 손상된 잔여 JSON 때문에 시작을 막지 않으며, 신규 프로필의 손상 JSON은 계속 거부한다. 두 경우를 구분해 검사한다. 실패한 검사를 건너뛰어 통과 수를 만든 것이 아니다.

## 배포 파일

```text
파일: release/EveryBackup-Setup-1.0.0-x64.exe
크기: 112,799,902 bytes
SHA-256: 85093453786170757c49aad59fee3e0824122fb7274a63834be16b35735d1298
서명: NotSigned
```

해시 텍스트는 `release/EveryBackup-Setup-1.0.0-x64.exe.sha256`에도 저장했다. 배포 EXE가 읽는 app.asar의 모든 out 파일과 최종 빌드 출력이 일치한다.

## 수행하지 않은 검증과 사용 범위

- 실제 NSIS 설치/업그레이드/제거, 바로가기, Windows 재로그인 자동 실행: 전용 VM에서 별도 검증 필요. 설치 파일 생성과 packaged EXE 실행 성공을 이 검사들의 성공으로 대신하지 않는다.
- Windows 서비스·로그인 전 실행·VSS, FTP/FTPS/SFTP, 다중 목적지, 백업 암호화·분할, SMTP, 자동 업데이트: 로컬 1.0 미지원.
- 하드웨어 전원 차단, 디스크 오류 주입, 모든 NTFS 메타데이터, 4GB+ 파일, 10만 파일 성능, UNC 인증, 모든 DPI/Windows 버전: 전체 검증 미수행.
- 보관 정책은 격리이며 영구 삭제 또는 저장 공간 확보 기능이 아니다. 격리된 백업은 복원할 수 있다.
- 잠겨 읽을 수 없는 파일은 백업 실패로 처리한다. 실행 중인 데이터베이스의 시점 일관성은 보장하지 않는다.

반복 실행 가능한 검사와 확인한 조건을 출시 근거로 사용한다. 범위 밖 기능이나 환경까지 “오류 없음”으로 표시하지 않는다.
