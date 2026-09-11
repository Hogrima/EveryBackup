# EveryBackup

Windows용 로컬 파일 백업 앱입니다.

- [한국어 README](README.ko.md)
- [English README](README.en.md)

## 빠른 시작

PowerShell에서 아래 한 줄을 실행하면 저장소를 내려받고 설치 프로그램을 빌드한 뒤 실행합니다. Git과 Node.js 24 이상이 필요합니다.

```powershell
git clone https://github.com/Hogrima/EveryBackup.git; Set-Location EveryBackup; npm.cmd ci; npm.cmd run dist:win; Start-Process '.\release\EveryBackup-Setup-1.0.0-x64.exe'
```

저장소가 비공개이므로 실행하는 GitHub 계정에 저장소 읽기 권한이 필요합니다.

자세한 설치·사용법은 언어별 README를 참고하세요.
