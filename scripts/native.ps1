param([ValidateSet('test','build','run','check','fmt')][string]$Action = 'test', [Parameter(ValueFromRemainingArguments=$true)][string[]]$CargoArgs)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
if (Test-Path -LiteralPath '.tools/cargo/bin/cargo.exe') {
    $env:CARGO_HOME = Join-Path (Get-Location) '.tools/cargo'
    $env:RUSTUP_HOME = Join-Path (Get-Location) '.tools/rustup'
    $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
}
$clang = Get-Item '.tools/llvm/*/bin/x86_64-w64-mingw32-clang.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if ($clang) {
    $env:PATH = "$($clang.Directory.FullName);$env:PATH"
    $env:CC = $clang.FullName
    $env:AR = Join-Path $clang.Directory.FullName 'llvm-ar.exe'
    $linker = Get-Item '.tools/rustup/toolchains/*/lib/rustlib/x86_64-pc-windows-gnu/bin/self-contained/x86_64-w64-mingw32-gcc.exe' | Select-Object -First 1
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $linker.FullName
}
$gcc = Join-Path (Get-Location) '.tools/w64/w64devkit/bin/gcc.exe'
if (Test-Path -LiteralPath $gcc) {
    $env:PATH = "$(Split-Path -Parent $gcc);$env:PATH"
    $env:CC = $gcc
    $env:AR = Join-Path (Split-Path -Parent $gcc) 'ar.exe'
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $gcc
}
$gccEh = Get-Item '.tools/rustup/toolchains/*/lib/rustlib/x86_64-pc-windows-gnu/lib/self-contained/libgcc_eh.a' -ErrorAction SilentlyContinue | Select-Object -First 1
if ($gccEh) { $env:LIBRARY_PATH = $gccEh.Directory.FullName }
if ($Action -eq 'build') { cargo build --release --locked @CargoArgs } else { cargo $Action @CargoArgs }
exit $LASTEXITCODE




