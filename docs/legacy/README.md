# EveryBackup

> 이 문서는 이전 Electron 1.0.1 기록입니다. 아래 명령은 더 이상 동작하지 않습니다. 현재 설치 방법은 [루트 README의 빠른 시작](../../README.md#빠른-시작)을 따르세요.

Windows용 로컬 파일 백업 앱입니다.

- [한국어 README](README.ko.md)
- [English README](README.en.md)

## 빠른 시작

PowerShell에서 아래 한 줄을 실행하면 저장소를 내려받고 설치 프로그램을 빌드한 뒤 실행합니다. Git과 Node.js 24 이상이 필요합니다.

```powershell
$repo = Join-Path $env:USERPROFILE 'EveryBackup'; if (Test-Path -LiteralPath (Join-Path $repo '.git')) { git -C $repo pull --ff-only } else { git clone https://github.com/Hogrima/EveryBackup.git $repo }; if ($LASTEXITCODE -ne 0) { throw 'Git clone/pull failed. Check repository access.' }; Set-Location -LiteralPath $repo; npm.cmd ci; if ($LASTEXITCODE -ne 0) { throw 'npm ci failed.' }; npm.cmd run dist:win; if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }; Start-Process -FilePath (Join-Path $repo 'release\EveryBackup-Setup-1.0.1-x64.exe')
```

저장소가 비공개이므로 실행하는 GitHub 계정에 저장소 읽기 권한이 필요합니다.

자세한 설치·사용법은 언어별 README를 참고하세요.
