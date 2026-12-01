# Checks the Windows DLL search lock-down on a release build of the device_report example:
# the image carries DependentLoadFlags 0x800, DirectML.dll is delay-loaded (both by
# check-imports.ps1), and a DirectML.dll planted next to the exe is never loaded. Needs
# `cargo build --release -p puw-core --example device_report` first and the model files in
# $env:PUW_MODELS_DIR.
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PWD 'target\release\examples\device_report.exe'
$models = $env:PUW_MODELS_DIR
if (-not (Test-Path $exe)) { throw "missing $exe" }

$fail = $false
function Check($ok, $what) {
    if ($ok) { "ok: $what" } else { "FAIL: $what"; $script:fail = $true }
}

& (Join-Path $PSScriptRoot 'check-imports.ps1') -Exe $exe
Check ($LASTEXITCODE -eq 0) 'the imports (check-imports.ps1)'

$work = Join-Path $env:RUNNER_TEMP 'planted'
$app = Join-Path $work 'app'
$helper = Join-Path $work 'helper'
New-Item -ItemType Directory -Force $app, $helper | Out-Null
Copy-Item $exe $app
Get-ChildItem (Split-Path $exe) -Filter *.dll | Copy-Item -Destination $app
Copy-Item "$env:SystemRoot\System32\version.dll" (Join-Path $app 'DirectML.dll')
# Plants named like system DLLs the exe may import: garbage files, so a load from here fails
# the exe's start.
foreach ($n in 'version.dll', 'dbghelp.dll') {
    Set-Content (Join-Path $app $n) 'not a dll'
}

$zip = Join-Path $work 'directml.zip'
Invoke-WebRequest 'https://www.nuget.org/api/v2/package/Microsoft.AI.DirectML/1.15.4' -OutFile $zip
Expand-Archive $zip (Join-Path $work 'nupkg')
Copy-Item (Join-Path $work 'nupkg\bin\x64-win\DirectML.dll') $helper

$run = Join-Path $app 'device_report.exe'
Push-Location $app
$out = & $run --cpu --expect-dml none $models 2>&1 | Out-String
Check ($LASTEXITCODE -eq 0 -and $out -match 'DirectML\.dll: not loaded') 'planted DirectML.dll is ignored'
$out
$out = & $run --expect-dml system $models 2>&1 | Out-String
Check ($LASTEXITCODE -eq 0 -and $out -notmatch 'planted') 'a bare-name DirectML.dll load skips the plant'
$out
$out = & $run --helper $helper --expect-dml $helper $models 2>&1 | Out-String
Check ($LASTEXITCODE -eq 0) 'the helper DirectML.dll is the one loaded'
$out
Pop-Location

if ($fail) { exit 1 }
