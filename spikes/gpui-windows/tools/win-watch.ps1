# Windows check for the GPUI spike. Not run yet. Start the spike first, then run this for the
# length of the test: it prints the foreground window once a second and ends with the spike's
# CPU and memory. Usage: powershell -File tools\win-watch.ps1 -Seconds 40
param([int]$Seconds = 40)

Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public class Fg {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
}
"@

$spike = Get-Process gpui-windows -ErrorAction Stop
$cpu0 = $spike.TotalProcessorTime
$t0 = Get-Date
for ($i = 0; $i -lt $Seconds; $i++) {
  $h = [Fg]::GetForegroundWindow()
  $sb = New-Object System.Text.StringBuilder 256
  [void][Fg]::GetWindowText($h, $sb, 256)
  $procId = 0
  [void][Fg]::GetWindowThreadProcessId($h, [ref]$procId)
  $name = (Get-Process -Id $procId -ErrorAction SilentlyContinue).ProcessName
  "{0:HH:mm:ss}  foreground: {1}  '{2}'" -f (Get-Date), $name, $sb.ToString()
  Start-Sleep -Seconds 1
}
$spike.Refresh()
$elapsed = ((Get-Date) - $t0).TotalSeconds
$cores = [Environment]::ProcessorCount
$cpuPct = 100 * ($spike.TotalProcessorTime - $cpu0).TotalSeconds / $elapsed / $cores
"spike CPU {0:N2}% of the machine over {1:N0} s; working set {2:N0} MB; private {3:N0} MB" -f `
  $cpuPct, $elapsed, ($spike.WorkingSet64 / 1MB), ($spike.PrivateMemorySize64 / 1MB)
