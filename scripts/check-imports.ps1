# Checks the imports of a Windows exe with dumpbin:
#   scripts/check-imports.ps1 -Exe <path> [-Standalone]
# Always: the image carries DependentLoadFlags 0x800 and DirectML.dll is a delay load import
# only. With -Standalone (the release exe): no VCRUNTIME, MSVCP or onnxruntime.dll import, so
# the exe runs with no DLLs beside it. Exits 1 on a failed check.
param(
    [Parameter(Mandatory)][string]$Exe,
    [switch]$Standalone
)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Exe)) { throw "missing $Exe" }

$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -property installationPath
$dumpbin = (Get-ChildItem "$vs\VC\Tools\MSVC" -Recurse -Filter dumpbin.exe | Where-Object FullName -like '*Hostx64\x64*' | Select-Object -First 1).FullName

$fail = $false
function Check($ok, $what) {
    if ($ok) { "ok: $what" } else { "FAIL: $what"; $script:fail = $true }
}

"exe: $Exe ($((Get-Item $Exe).Length) bytes)"
$loadconfig = (& $dumpbin /nologo /loadconfig $Exe) -join "`n"
$loadconfig -split "`n" | Select-String 'Dependent' | ForEach-Object { $_.Line }
Check ($loadconfig -match '(?im)^\s*0*800\s+Dependent Load Flag') 'DependentLoadFlags is 0x800'

$deps = (& $dumpbin /nologo /dependents $Exe) -join "`n"
$deps
$parts = $deps -split '(?i)delay load dependencies'
Check ($parts.Count -eq 2) 'the image has delay load dependencies'
if ($parts.Count -eq 2) {
    Check ($parts[0] -notmatch '(?i)DirectML\.dll') 'DirectML.dll is not a normal import'
    Check ($parts[1] -match '(?i)DirectML\.dll') 'DirectML.dll is a delay load import'
}
if ($Standalone) {
    foreach ($p in 'VCRUNTIME', 'MSVCP', 'onnxruntime\.dll') {
        Check ($deps -notmatch "(?i)$p") "no $($p -replace '\\', '') import"
    }
}

if ($fail) { exit 1 }
