# 에브리백업 1.0.0

Electron 기반 Windows 로컬 파일 백업 앱입니다. 이번 1.0은 실제 파일 백업·예약·압축·복원·보관에 집중한 앱 모드 릴리스입니다. Cobian의 모든 기능이 완성된 버전은 아닙니다. 실제 검증 결과는 [검증 기록](docs/VERIFICATION.md), 잔여 범위는 [기능 추적표](docs/FEATURE_MATRIX.md)에 명시합니다.

## 설치와 첫 백업

1. `release/EveryBackup-Setup-1.0.0-x64.exe`를 실행해 설치합니다. 설치 없이 확인하려면 `release/win-unpacked/EveryBackup.exe`를 실행할 수 있습니다. 이 경우 `win-unpacked` 폴더 전체가 필요합니다.
2. **새 백업 작업**에서 원본 파일/폴더, 독립된 저장 폴더, 백업 타입과 스케줄을 지정합니다.
3. ZIP·7z 압축은 별도로 설치된 7-Zip이 필요합니다. **설정**에서 해당 설치의 `7z.exe` 경로를 지정하세요. 기본값은 `C:\Program Files\7-Zip\7z.exe`입니다.
4. 작업을 실행한 뒤 **복원**에서 성공한 시점을 선택하고 새 폴더로 복원해 확인합니다.
5. **설정 → Windows 로그인 시 자동 실행**과 **트레이에서 시작**을 켜면 로그인 후 예약을 처리합니다. 예약은 앱/트레이가 실행 중일 때만 동작합니다.

## 제공 기능

| 기능 | 동작 |
|---|---|
| Full | 전체 파일과 폴더 스냅샷 |
| Incremental | 직전 성공 데이터 백업과 비교; 필요한 부모 체인 보존 |
| Differential | 마지막 Full과 비교 |
| Dummy | 파일 없이 실행 전/후/실패/마무리 이벤트 실행 |
| 예약 | 수동, 한 번, 분 간격, 매일, 매주, 매월, 매년; 놓친 예약 한 번으로 병합 |
| 압축 | 무압축, ZIP, 7z; 압축 검사와 실제 복원 시 저장 파일 해시 검증 |
| 복원 | 새 폴더/빈 폴더에 시점 복원; 혼합 체인, 빈 폴더, 한글, 0바이트 파일 지원 |
| 보관 | Full 세대·기간·고정 및 조상 보호; 계획 미리보기와 격리; 성공 후 자동 격리 선택 |
| 필터 | glob 제외, glob/정규식/크기/날짜 포함·제외 규칙 |
| 이벤트 | 프로그램 및 Windows 서비스 시작/중지, 인자 배열, 시간 제한, 실패 정책 |
| 상태 저장 | SQLite WAL; JSON v1 이전; 삭제한 작업의 이력 및 복원 보존 |

격리는 파일을 같은 저장소의 `.quarantine`으로 이동하며 **디스크 공간을 확보하거나 영구 삭제하지 않습니다.** 필요 없는 격리 세트를 사용자가 직접 삭제하면 해당 복원 지점은 더 이상 사용할 수 없습니다. 자동 격리는 기본값에서 꺼져 있습니다.

Windows 서비스로 로그인 전에 실행, VSS, 원격 FTP/FTPS/SFTP, 다중 목적지, 백업 암호화, SMTP 보고, 자동 업데이트는 이 로컬 1.0에 포함되지 않습니다. 읽기 잠금이 걸린 파일은 실패하며, 실행 중인 데이터베이스의 일관된 스냅샷을 보장하지 않습니다. 일반 파일/폴더와 내용·수정 시각을 다루며 NTFS ACL·ADS·EFS의 완전 보존이나 디스크 이미지를 제공하지 않습니다.

## 개발 및 검증

개발 환경: Node.js 24 이상. 앱은 Electron 런타임을 포함하므로 사용자 PC에 Node.js 설치가 필요하지 않습니다.

```powershell
npm ci
npm run dev
npm run check
npm run smoke:electron
npm run dist:win
npm run smoke:packaged
```

`smoke:electron`은 개발 Electron, `smoke:packaged`는 실제 `release/win-unpacked/EveryBackup.exe`에서 IPC·Worker·복원·예약·보관을 검증합니다. 둘 다 `.test-data`의 별도 프로필을 사용하고 사용자 자동 실행 등록을 변경하지 않습니다. 테스트가 설치/재로그인 검증을 대신하지는 않습니다. `preview:web`는 UI 예시 화면이며 실제 파일을 백업하지 않습니다.

## 저장 위치

- 설정/이력: `%APPDATA%\EveryBackup\data\everybackup.db`
- 백업: `<선택한 저장 폴더>\EveryBackup\<작업 UUID>\<시각>_<타입>_<실행 UUID>`
- 격리: 해당 작업 폴더의 `.quarantine`

앱을 제거해도 사용자 백업 폴더와 설정을 자동 삭제하지 않도록 설치 프로그램을 구성했습니다. 설치 파일은 코드 서명되지 않았습니다. 설치·업데이트·제거 및 재로그인의 실제 검증 범위는 [Windows 배포 문서](docs/WINDOWS_DISTRIBUTION.md)를 참고하세요.

[현재 설계](docs/ARCHITECTURE.md) · [수정 및 후속 개발 지시](docs/AI_HANDOFF.md) · [수정 전 독립 검증](docs/REVIEW-1.0.0.md)
