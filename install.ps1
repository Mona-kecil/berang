# Installs Berang from its latest GitHub release, or updates it.
# usage: irm https://raw.githubusercontent.com/Mona-kecil/berang/main/install.ps1 | iex
& {
    $ErrorActionPreference = "Stop"
    $ProgressPreference = "SilentlyContinue"
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $url = if ($env:BERANG_URL) { $env:BERANG_URL } else { "https://github.com/Mona-kecil/berang/releases/latest/download/Berang-Setup.exe" }

    if (-not [Environment]::Is64BitOperatingSystem) { throw "Berang needs 64-bit Windows." }
    if ([Environment]::OSVersion.Version.Build -lt 19041) { throw "Berang needs Windows 10 version 2004 or later." }

    $folder = Join-Path ([IO.Path]::GetTempPath()) "berang-$([guid]::NewGuid())"
    New-Item -ItemType Directory -Path $folder | Out-Null
    try {
        $setup = Join-Path $folder "Berang-Setup.exe"
        Write-Host "Downloading Berang..."
        try {
            Invoke-WebRequest $url -OutFile $setup -UseBasicParsing
            $expected = (Invoke-WebRequest "$url.sha256" -UseBasicParsing).Content
        } catch {
            throw "Couldn't download $url"
        }
        if ($expected -is [byte[]]) { $expected = [Text.Encoding]::ASCII.GetString($expected) }
        if ((Get-FileHash $setup -Algorithm SHA256).Hash.ToLower() -ne $expected.Trim().ToLower()) {
            throw "The download is damaged. Run the installer again."
        }

        # The installer is for the current user, so it asks for no administrator. It closes a running Berang first.
        $install = Start-Process $setup -ArgumentList "/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS" -Wait -PassThru
        if ($install.ExitCode -ne 0) { throw "The installer stopped with code $($install.ExitCode). Nothing was changed." }
    } finally {
        Remove-Item -Recurse -Force $folder -ErrorAction SilentlyContinue
    }

    $entry = Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6AAFA026-0410-47EE-9DDC-72034C239906}_is1"
    $program = Join-Path $entry.InstallLocation "berang-app.exe"
    Write-Host "Installed $($entry.DisplayVersion) in $($entry.InstallLocation). Opening Berang..."
    Start-Process $program -ArgumentList "--open"
}
