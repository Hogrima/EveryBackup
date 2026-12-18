<#
.SYNOPSIS
  에브리백업 Rust 설치 도우미 (최신 버전만 설치).

.DESCRIPTION
  GitHub 저장소 Hogrima/EveryBackup의 최신 릴리스에서 Rust 설치 파일과 .sha256을 내려받아
  SHA-256을 확인한 뒤 설치합니다. 이전 버전이나 Electron 버전은 설치하지 않습니다.
  공개 저장소이므로 GitHub 계정이나 GitHub CLI 없이 HTTPS로 내려받습니다.
  설치는 현재 사용자 범위(%LOCALAPPDATA%\Programs\EveryBackupRust)이며 관리자 권한이 필요 없습니다.

.PARAMETER Silent
  설치 화면 없이 설치합니다(NSIS /S).

.PARAMETER DownloadOnly
  설치하지 않고 확인된 설치 파일만 지정 폴더에 저장합니다(배포 점검용).

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File install.ps1
#>
[CmdletBinding()]
param(
    [switch]$Silent,
    [string]$DownloadOnly
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Repo = 'Hogrima/EveryBackup'
$InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\EveryBackupRust'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

function Write-Step([string]$Message) { Write-Host "[에브리백업] $Message" -ForegroundColor Cyan }
function Write-Note([string]$Message) { Write-Host "[에브리백업] $Message" -ForegroundColor Yellow }

$assetPattern = '^EveryBackup-Rust-Setup-.+-x64\.exe$'

$headers = @{ 'User-Agent' = 'EveryBackup-Installer'; 'Accept' = 'application/vnd.github+json' }

$previousEncoding = [Console]::OutputEncoding
try {
    [Console]::OutputEncoding = [Text.Encoding]::UTF8

    # 2. 릴리스와 자산 찾기
    Write-Step "최신 릴리스를 확인합니다 ($Repo)"
    try {
        $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $headers
    } catch {
        throw "최신 릴리스를 읽지 못했습니다. 인터넷 연결을 확인하세요. ($($_.Exception.Message))"
    }
    $asset = @($release.assets | Where-Object { $_.name -match $assetPattern }) | Select-Object -First 1
    if (-not $asset) { throw "최신 릴리스($($release.tag_name))에 Rust 설치 파일이 없습니다. 설치하지 않았습니다." }
    $hashAsset = @($release.assets | Where-Object { $_.name -eq "$($asset.name).sha256" }) | Select-Object -First 1
    if (-not $hashAsset) { throw "$($asset.name).sha256 이 릴리스에 없어 파일을 확인할 수 없습니다." }

    # 3. 새 임시 폴더에 내려받기
    $work = Join-Path ([IO.Path]::GetTempPath()) ("EveryBackup-install-" + [Guid]::NewGuid().ToString('N').Substring(0, 8))
    New-Item -ItemType Directory -Path $work | Out-Null
    Write-Step "$($release.tag_name) / $($asset.name) ($([Math]::Round($asset.size / 1MB, 1)) MB) 을 내려받습니다"
    foreach ($a in @($asset, $hashAsset)) {
        Invoke-WebRequest -Uri $a.browser_download_url -OutFile (Join-Path $work $a.name) -UseBasicParsing -Headers @{ 'User-Agent' = 'EveryBackup-Installer' }
    }
} finally {
    [Console]::OutputEncoding = $previousEncoding
}

# 4. SHA-256 확인
$file = Join-Path $work $asset.name
$expected = ((Get-Content -LiteralPath (Join-Path $work $hashAsset.name) -Raw).Trim() -split '\s+')[0].ToLowerInvariant()
$actual = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
if ($expected -notmatch '^[0-9a-f]{64}$' -or $expected -ne $actual) {
    throw "SHA-256이 일치하지 않습니다. 파일을 실행하지 않았습니다.`n  기대값: $expected`n  실제값: $actual`n  파일: $file"
}
Write-Step "SHA-256 확인 완료 ($actual)"

# 5. 7-Zip 안내 (ZIP/7z 압축·비밀번호에 필요)
$sevenZip = @("$env:ProgramFiles\7-Zip\7z.exe", "${env:ProgramFiles(x86)}\7-Zip\7z.exe") | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (-not $sevenZip) { Write-Note '7-Zip이 없습니다. ZIP/7z 압축과 압축 비밀번호를 쓰려면 7-Zip을 설치하세요 (예: winget install 7zip.7zip --source winget).' }

if ($DownloadOnly) {
    New-Item -ItemType Directory -Force -Path $DownloadOnly | Out-Null
    $target = Join-Path $DownloadOnly $asset.name
    if (Test-Path -LiteralPath $target) { throw "같은 이름의 파일이 이미 있어 덮어쓰지 않았습니다: $target" }
    Move-Item -LiteralPath $file -Destination $target
    Remove-Item -LiteralPath $work -Recurse -Force
    Write-Step "설치하지 않고 확인된 설치 파일만 저장했습니다: $target"
    return
}

# 6. 설치 (실행 중이면 덮어쓸 수 없으므로 먼저 종료 요청)
$running = @(Get-Process -Name EveryBackup -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($InstallDir, [StringComparison]::OrdinalIgnoreCase) })
if ($running.Count -gt 0) {
    if ($Silent) { throw "에브리백업이 실행 중입니다. 트레이 아이콘에서 '앱 종료'로 끈 뒤 다시 실행하세요." }
    Write-Note "에브리백업이 실행 중입니다. 트레이 아이콘에서 '앱 종료'로 끈 뒤 Enter를 누르세요."
    [void](Read-Host)
}

Write-Step ($(if ($Silent) { '설치 중입니다 (화면 없이)' } else { '설치 프로그램을 엽니다' }))
# Start-Process rejects an empty -ArgumentList, so pass it only for the silent install.
$startArgs = @{ FilePath = $file; Wait = $true; PassThru = $true }
if ($Silent) { $startArgs.ArgumentList = '/S' }
$process = Start-Process @startArgs
if ($process.ExitCode -ne 0) { throw "설치 프로그램이 오류 코드 $($process.ExitCode)로 끝났습니다. 내려받은 파일: $file" }

$installed = (Get-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\EveryBackupRust' -ErrorAction SilentlyContinue).DisplayVersion
if ($installed) {
    Remove-Item -LiteralPath $work -Recurse -Force
    Write-Step "설치 완료: 에브리백업 Rust $installed ($InstallDir)"
    Write-Step '바탕 화면 또는 시작 메뉴의 "에브리백업 Rust"로 실행하세요.'
} else {
    Write-Note "설치가 확인되지 않았습니다(취소했을 수 있음). 내려받은 파일: $file"
}
