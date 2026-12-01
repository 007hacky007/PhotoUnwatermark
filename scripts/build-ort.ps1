# Builds ONNX Runtime v1.31.0 for Windows x64 with DirectML and the static MSVC runtime (/MT),
# as static libraries, then trims the build folder to the *.lib files ort-sys links.
#
#   scripts/build-ort.ps1 -OutDir <dir>
#
# Afterwards set ORT_LIB_PATH=<OutDir>/Release and ORT_LIB_PROFILE=Release for the cargo build.
# (build.bat puts the CMake tree in <OutDir>/Release, the libs in <OutDir>/Release/Release and the
# dependencies in <OutDir>/Release/_deps: the layout ort-sys expects for a source build.)
param(
    [Parameter(Mandatory = $true)][string]$OutDir
)
$ErrorActionPreference = 'Stop'

$Tag = 'v1.31.0'
# github.com/microsoft/onnxruntime is gone (404), so the source comes from the pykeio mirror.
# The commit must be the one Microsoft's own 1.31.0 wheels report (git-commit-id=402979a).
$Repo = 'https://github.com/pykeio/onnxruntime.git'
$Commit = '402979ac1bef89dcd55add41eaa7277c407599eb'
$BuildArgs = @(
    '--config', 'Release', '--parallel', '--skip_tests', '--use_dml',
    '--enable_msvc_static_runtime', '--no_telemetry', '--cmake_generator', 'Visual Studio 18 2026'
)

Write-Host "ORT tag: $Tag ($Commit) from $Repo"
Write-Host "build.bat flags: $($BuildArgs -join ' ') --build_dir <OutDir>"

$OutDir = [System.IO.Path]::GetFullPath($OutDir)
$src = Join-Path ([System.IO.Path]::GetTempPath()) 'onnxruntime-src'
if (Test-Path $src) { Remove-Item $src -Recurse -Force }
git clone --depth 1 --branch $Tag --recurse-submodules --shallow-submodules $Repo $src
if ($LASTEXITCODE -ne 0) { throw "git clone failed" }
$head = git -C $src rev-parse HEAD
if ($head -ne $Commit) { throw "$Tag is $head in the mirror, expected $Commit" }

New-Item -ItemType Directory -Force $OutDir | Out-Null
Push-Location $src
try {
    & .\build.bat @BuildArgs --build_dir $OutDir
    if ($LASTEXITCODE -ne 0) { throw "build.bat failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

# Trim: keep only the static libraries, with their relative paths.
$root = Join-Path $OutDir 'Release'
$before = (Get-ChildItem $OutDir -Recurse -File | Measure-Object Length -Sum).Sum
Get-ChildItem $root -Recurse -File | Where-Object { $_.Extension -ne '.lib' } | Remove-Item -Force
# Also drop empty (zero-length) .lib files.
Get-ChildItem $root -Recurse -File -Filter *.lib | Where-Object { $_.Length -lt 1 } | Remove-Item -Force
Get-ChildItem $OutDir -Directory -Recurse | Sort-Object { $_.FullName.Length } -Descending |
    Where-Object { -not (Get-ChildItem $_.FullName -Force) } | Remove-Item -Force
$after = (Get-ChildItem $OutDir -Recurse -File | Measure-Object Length -Sum).Sum
"trimmed {0:N0} MB -> {1:N0} MB" -f ($before / 1MB), ($after / 1MB)
Get-ChildItem $root -Recurse -File -Filter *.lib | ForEach-Object { $_.FullName.Substring($OutDir.Length) } | Sort-Object
