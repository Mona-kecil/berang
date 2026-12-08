# Builds build/Berang-Setup.exe, Berang's per-user Windows installer, from the GPUI app and WinSparkle.
# It is unsigned, so Windows' SmartScreen warns about it (docs/cross-platform-plan.md, Decisions).
#
#   -Version   the release's version, such as 0.2.0. It becomes the app's version and the installer's.
#   -Binary    a berang-app.exe that is already built. Without it, this runs `cargo build --release`.
#
# Needs Inno Setup 6 (ISCC.exe on the PATH or in its usual folders).
param(
    [string]$Version = "0.0.0",
    [string]$Binary
)

$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$app = (Resolve-Path (Join-Path $here "..\..")).Path
$build = Join-Path $here "build"

if (-not $Binary) {
    # A static C runtime keeps the program from needing the Visual C++ Redistributable, which a clean Windows 11 lacks.
    # Setting RUSTFLAGS overrides .cargo/config.toml, so keep x86-64-v3 for xn's AVX2 kernels.
    $env:RUSTFLAGS = "-C target-cpu=x86-64-v3 -C target-feature=+crt-static"
    $env:BERANG_VERSION = $Version
    Push-Location $app
    try {
        cargo build --locked --release
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
        $target = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory
    } finally {
        Pop-Location
    }
    $Binary = Join-Path $target "release\berang-app.exe"
}
if (-not (Test-Path $Binary)) { throw "no program at $Binary" }

Remove-Item -Recurse -Force $build -ErrorAction SilentlyContinue
$stage = Join-Path $build "stage"
New-Item -ItemType Directory -Force $stage | Out-Null

$winsparkle = & (Join-Path $here "fetch-winsparkle.ps1") -Destination (Join-Path $build "WinSparkle")

Copy-Item $Binary (Join-Path $stage "berang-app.exe")
Copy-Item (Join-Path $winsparkle "x64\Release\WinSparkle.dll") $stage
Copy-Item (Join-Path $winsparkle "COPYING") (Join-Path $stage "WinSparkle-LICENSE.txt")
Copy-Item (Join-Path $app "..\LICENSE") (Join-Path $stage "LICENSE.txt")

$iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    $iscc = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) { throw "Inno Setup 6 isn't installed. Run: choco install innosetup" }

& $iscc "/DVersion=$Version" "/DStage=$stage" "/O$build" (Join-Path $here "berang.iss")
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed" }

$setup = Join-Path $build "Berang-Setup.exe"
(Get-FileHash $setup -Algorithm SHA256).Hash.ToLower() | Set-Content -NoNewline "$setup.sha256"
Write-Host "$setup is built, for version $Version"
