# Asks the real WinSparkle.dll whether a feed has an update for a given version of Berang, and checks the answer.
# WinSparkle picks the item for itself, so this proves which item Windows takes (the tests in
# ../test_appcast.py check the same rules without Windows). It serves the feed from this machine and never opens
# an update window: the process ends as soon as WinSparkle has answered.
#
#   .\check-feed.ps1 -Dll WinSparkle.dll -Feed appcast.xml -Version 0.1.0 -Expect found
#
# -Expect found: the feed has an update for that version. -Expect none: it has none.
param(
    [Parameter(Mandatory)][string]$Dll,
    [Parameter(Mandatory)][string]$Feed,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][ValidateSet("found", "none")][string]$Expect
)

$ErrorActionPreference = "Stop"
$Dll = (Resolve-Path $Dll).Path
$Feed = (Resolve-Path $Feed).Path

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class WinSparkleProbe
{
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    public delegate void Notice();

    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr LoadLibraryW(string path);
    [DllImport("WinSparkle.dll", CallingConvention = CallingConvention.Cdecl)]
    static extern void win_sparkle_init();
    [DllImport("WinSparkle.dll", CallingConvention = CallingConvention.Cdecl)]
    static extern void win_sparkle_set_registry_path([MarshalAs(UnmanagedType.LPStr)] string path);
    [DllImport("WinSparkle.dll", CallingConvention = CallingConvention.Cdecl)]
    static extern void win_sparkle_set_appcast_url([MarshalAs(UnmanagedType.LPStr)] string url);
    [DllImport("WinSparkle.dll", CallingConvention = CallingConvention.Cdecl)]
    static extern void win_sparkle_set_app_details(
        [MarshalAs(UnmanagedType.LPWStr)] string company,
        [MarshalAs(UnmanagedType.LPWStr)] string app,
        [MarshalAs(UnmanagedType.LPWStr)] string version);
    [DllImport("WinSparkle.dll", CallingConvention = CallingConvention.Cdecl)]
    static extern void win_sparkle_set_automatic_check_for_updates(int state);
    [DllImport("WinSparkle.dll", CallingConvention = CallingConvention.Cdecl)]
    static extern void win_sparkle_set_error_callback(Notice callback);
    [DllImport("WinSparkle.dll", CallingConvention = CallingConvention.Cdecl)]
    static extern void win_sparkle_set_did_find_update_callback(Notice callback);
    [DllImport("WinSparkle.dll", CallingConvention = CallingConvention.Cdecl)]
    static extern void win_sparkle_set_did_not_find_update_callback(Notice callback);
    [DllImport("WinSparkle.dll", CallingConvention = CallingConvention.Cdecl)]
    static extern void win_sparkle_check_update_without_ui();

    public static volatile int Found;
    public static volatile int NotFound;
    public static volatile int Failed;

    // WinSparkle calls these from a thread of its own, so they only count.
    static readonly Notice OnFound = delegate { Found = Found + 1; };
    static readonly Notice OnNotFound = delegate { NotFound = NotFound + 1; };
    static readonly Notice OnFailed = delegate { Failed = Failed + 1; };

    public static void Ask(string dll, string registryPath, string url, string version)
    {
        if (LoadLibraryW(dll) == IntPtr.Zero)
            throw new Exception("WinSparkle.dll would not load: " + Marshal.GetLastWin32Error());
        win_sparkle_set_registry_path(registryPath);
        win_sparkle_set_appcast_url(url);
        win_sparkle_set_app_details("Berang", "Berang feed check", version);
        win_sparkle_set_automatic_check_for_updates(0);
        win_sparkle_set_did_find_update_callback(OnFound);
        win_sparkle_set_did_not_find_update_callback(OnNotFound);
        win_sparkle_set_error_callback(OnFailed);
        win_sparkle_init();
        win_sparkle_check_update_without_ui();
    }
}
"@

$registry = "Software\BerangFeedCheck"
$port = Get-Random -Minimum 20000 -Maximum 40000
$folder = Split-Path $Feed
$server = Start-Process python -ArgumentList "-m", "http.server", $port, "--bind", "127.0.0.1", "--directory", $folder -PassThru -WindowStyle Hidden
try {
    $url = "http://127.0.0.1:$port/$(Split-Path $Feed -Leaf)"
    $deadline = (Get-Date).AddSeconds(20)
    while ($true) {
        try { Invoke-WebRequest $url -UseBasicParsing | Out-Null; break } catch {
            if ((Get-Date) -gt $deadline) { throw "the feed server didn't start" }
            Start-Sleep -Milliseconds 300
        }
    }

    [WinSparkleProbe]::Ask($Dll, $registry, $url, $Version)
    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline -and ([WinSparkleProbe]::Found + [WinSparkleProbe]::NotFound + [WinSparkleProbe]::Failed) -eq 0) {
        Start-Sleep -Milliseconds 200
    }
    $answer = if ([WinSparkleProbe]::Failed -gt 0) { "failed" } elseif ([WinSparkleProbe]::Found -gt 0) { "found" } elseif ([WinSparkleProbe]::NotFound -gt 0) { "none" } else { "timed out" }
    Write-Host "WinSparkle at version $Version asked $(Split-Path $Feed -Leaf): $answer (expected $Expect; callbacks: found $([WinSparkleProbe]::Found), none $([WinSparkleProbe]::NotFound), failed $([WinSparkleProbe]::Failed))"
    $ok = $answer -eq $Expect
} finally {
    Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force "HKCU:\$registry" -ErrorAction SilentlyContinue
}
# Leave without win_sparkle_cleanup: a found update has opened WinSparkle's window, and the process must not wait for it.
[Environment]::Exit($(if ($ok) { 0 } else { 1 }))
