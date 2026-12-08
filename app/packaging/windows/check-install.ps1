# Installs Berang-Setup.exe silently, installs it again as an update, and uninstalls it, and checks what Windows
# is left with each time. It runs on CI's Windows runner, where nobody can click, so it proves what a Windows 11 user
# would see in the installer's folders and settings, not how the wizard looks.
#
#   .\check-install.ps1 -Setup build\Berang-Setup.exe -Version 0.2.0
param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$Version
)

$ErrorActionPreference = "Stop"
$Setup = (Resolve-Path $Setup).Path
$appId = "{6AAFA026-0410-47EE-9DDC-72034C239906}_is1"
$install = Join-Path $env:LOCALAPPDATA "Programs\Berang"
$data = Join-Path $env:LOCALAPPDATA "Berang"
$shortcut = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Berang.lnk"
$userKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$appId"
$machineKey = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$appId"
$machineKey32 = "HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\$appId"

function Assert($condition, $message) {
    if (-not $condition) { throw "FAILED: $message" }
    Write-Host "ok: $message"
}

function Run($file, $arguments) {
    $process = Start-Process $file -ArgumentList $arguments -Wait -PassThru
    Assert ($process.ExitCode -eq 0) "$(Split-Path $file -Leaf) $($arguments -join ' ') exited with 0, not $($process.ExitCode)"
}

$silent = @("/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART")

# What Berang saved before this install, as a copy of the data folder from an earlier build.
New-Item -ItemType Directory -Force $data | Out-Null
$settings = Join-Path $data "gpui-settings.json"
$positions = Join-Path $data "gpui-positions.json"
Set-Content -LiteralPath $settings -Value '{"speed":2.5,"keep_seconds":60,"has_read":true}' -NoNewline
Set-Content -LiteralPath $positions -Value '{"file:///c/book.epub":{"paragraph":42}}' -NoNewline
$settingsBefore = Get-Content -Raw $settings
$positionsBefore = Get-Content -Raw $positions

Write-Host "--- install"
Run $Setup ($silent + @("/LOG=$env:RUNNER_TEMP\install.log"))
Assert (Test-Path "$install\berang-app.exe") "the program is in $install, under the user's own folders"
Assert (Test-Path "$install\WinSparkle.dll") "WinSparkle.dll is beside the program, where the updater looks for it"
Assert (Test-Path "$install\unins000.exe") "an uninstaller is installed"
Assert (Test-Path $shortcut) "the Start menu has a Berang entry"
Assert (Test-Path $userKey) "Apps & features lists Berang under the current user"
Assert (-not (Test-Path $machineKey) -and -not (Test-Path $machineKey32)) "nothing was written for all users, so no administrator was needed"
Assert ((Get-ItemProperty $userKey).DisplayVersion -eq $Version) "Apps & features says version $Version"
Assert ($install -ne $data) "the program and its data are in separate folders"
Assert ((Get-Content -Raw $settings) -eq $settingsBefore -and (Get-Content -Raw $positions) -eq $positionsBefore) "the install left the saved settings and positions as they were"

Write-Host "--- the installed program starts, and finds its updater"
$log = Join-Path $env:RUNNER_TEMP "berang-run.log"
Remove-Item $log -ErrorAction SilentlyContinue
# Berang rewrites its settings file as it runs, so it runs on a folder of its own, not on the saved settings under test.
$env:BERANG_DATA_DIR = Join-Path $env:RUNNER_TEMP "berang-run-data"
$berang = Start-Process "$install\berang-app.exe" -ArgumentList "--log", $log -PassThru
try {
    $deadline = (Get-Date).AddSeconds(60)
    while ((Get-Date) -lt $deadline -and -not $berang.HasExited -and -not ((Test-Path $log) -and (Select-String -Path $log -Pattern "updates (on|off)" -Quiet))) {
        Start-Sleep -Milliseconds 500
    }
    Assert (-not $berang.HasExited) "Berang is still running after it started"
    $line = (Select-String -Path $log -Pattern "updates (on|off)").Line
    Assert ($line -match "updates on") "the updater started: $line"
} finally {
    if (-not $berang.HasExited) { Stop-Process -Id $berang.Id -Force }
}

Write-Host "--- update (the same installer over the install)"
Run $Setup ($silent + @("/CLOSEAPPLICATIONS", "/LOG=$env:RUNNER_TEMP\update.log"))
Assert (Test-Path "$install\berang-app.exe") "the program is still installed"
Assert (@(Get-ChildItem "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall" | Where-Object { $_.PSChildName -eq $appId }).Count -eq 1) "the update didn't add a second entry to Apps & features"
Assert ((Get-Content -Raw $settings) -eq $settingsBefore -and (Get-Content -Raw $positions) -eq $positionsBefore) "the update left the saved settings and positions as they were"

Write-Host "--- uninstall"
Run "$install\unins000.exe" $silent
# The uninstaller hands over to a copy of itself, and removes its entry in Apps & features last.
$deadline = (Get-Date).AddSeconds(60)
while ((Get-Date) -lt $deadline -and (Test-Path $userKey)) { Start-Sleep -Milliseconds 500 }
Assert (-not (Test-Path "$install\berang-app.exe")) "the program is gone"
Assert (-not (Test-Path $shortcut)) "the Start menu entry is gone"
Assert (-not (Test-Path $userKey)) "Apps & features no longer lists Berang"
Assert ((Get-Content -Raw $settings) -eq $settingsBefore -and (Get-Content -Raw $positions) -eq $positionsBefore) "the uninstall left the saved settings and positions as they were"

Remove-Item -Recurse -Force $data
Write-Host "Installer checks passed."
