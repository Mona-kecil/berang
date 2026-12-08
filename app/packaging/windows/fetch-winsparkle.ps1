# Downloads WinSparkle, checks it against its checksum, and prints the folder it unpacked to. That folder holds
# x64\Release\WinSparkle.dll, bin\winsparkle-tool.exe, and COPYING. The installer, the feed checks, and CI all use
# this one release.
param([Parameter(Mandatory)][string]$Destination)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$version = "0.9.4"
$sha = "6037df37fc263bd1650a1c4949681a9d40ffe991d01f35892a406cb5d103c976"

New-Item -ItemType Directory -Force $Destination | Out-Null
$zip = Join-Path $Destination "WinSparkle-$version.zip"
Invoke-WebRequest "https://github.com/vslavik/winsparkle/releases/download/v$version/WinSparkle-$version.zip" -OutFile $zip
if ((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower() -ne $sha) { throw "WinSparkle's download doesn't match its checksum" }
Expand-Archive $zip -DestinationPath $Destination -Force
Join-Path $Destination "WinSparkle-$version"
