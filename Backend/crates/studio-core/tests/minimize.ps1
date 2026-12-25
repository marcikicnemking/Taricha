# Apps inside go down with Taricha and come back with it. On Windows, by hand:
#   powershell -ExecutionPolicy Bypass -File minimize.ps1 <window helper .exe>
# It uses three small windows of its own, for about 20 seconds.
param($helper, $title, $x, $y)
if ($title) {
  Add-Type -A System.Windows.Forms
  $f = New-Object Windows.Forms.Form
  $f.Text = $title; $f.StartPosition = 'Manual'; $f.SetBounds($x, $y, 900, 560)
  [Windows.Forms.Application]::Run($f)
  exit
}
Add-Type @'
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern void SwitchToThisWindow(IntPtr h, bool a);
  [DllImport("user32.dll")] public static extern bool GetLayeredWindowAttributes(IntPtr h, out uint k, out byte a, out uint f);
}
'@
$me = $MyInvocation.MyCommand.Path
function Quiet($program, $arguments) {
  $s = New-Object Diagnostics.ProcessStartInfo $program, $arguments
  $s.UseShellExecute = $false; $s.CreateNoWindow = $true
  $s.RedirectStandardInput = $s.RedirectStandardOutput = $true
  [Diagnostics.Process]::Start($s)
}
function Form($title, $x, $y) {
  $p = Quiet powershell "-NoProfile -ExecutionPolicy Bypass -File `"$me`" form `"$title`" $x $y"
  for ($i = 0; $i -lt 60 -and $p.MainWindowTitle -ne $title; $i++) { Start-Sleep -m 200; $p.Refresh() }
  $p
}
$n = Form 'Taricha test' 100 60; $a = Form 'InsideA' 300 200; $b = Form 'InsideB' 320 220
$h = Quiet $helper "$($n.Id) x"
$null = $h.StandardOutput.ReadLine()
$place = "place`t880`t520`t1`t0`tA|powershell|InsideA|0|10|10|400|400|1|0|0|;B|powershell|InsideB|0|430|10|400|400|1|0|0|`t0|0|880|520"
$script:bad = 0
# down: which of Taricha, A and B should be minimized. The others must be in sight.
function Check($what, $down) {
  for ($k = 0; $k -lt 12; $k++) { $h.StandardInput.WriteLine($place); $h.StandardInput.Flush(); $null = $h.StandardOutput.ReadLine(); Start-Sleep -m 100 }
  $now = ''
  foreach ($w in $n, $a, $b) { if ([W]::IsIconic($w.MainWindowHandle)) { $now += $w.MainWindowTitle[-1] } }
  $seen = $true
  foreach ($w in $a, $b) {
    $k = 0; $al = 0; $f = 0
    $null = [W]::GetLayeredWindowAttributes($w.MainWindowHandle, [ref]$k, [ref]$al, [ref]$f)
    if (![W]::IsIconic($w.MainWindowHandle) -and $al -ne 255) { $seen = $false }
  }
  $ok = $now -ceq $down -and $seen
  if (!$ok) { $script:bad++ }
  "$(if ($ok) { 'ok  ' } else { 'FAIL' }) $what (down: '$now', in sight: $seen)"
}
try {
  [W]::SwitchToThisWindow($a.MainWindowHandle, $true)
  Check 'both are inside' ''
  $null = [W]::ShowWindow($n.MainWindowHandle, 6); Check 'Taricha is minimized' 'tAB'
  $null = [W]::ShowWindow($n.MainWindowHandle, 9); Check 'Taricha is back' ''
  $null = [W]::ShowWindow($n.MainWindowHandle, 6); Check 'minimized again' 'tAB'
  $null = [W]::ShowWindow($a.MainWindowHandle, 9); Check 'A clicked in the taskbar brings all back' ''
  $null = [W]::ShowWindow($a.MainWindowHandle, 6); Check 'A is minimized by itself' 'A'
  $null = [W]::ShowWindow($n.MainWindowHandle, 6); Check 'then Taricha' 'tAB'
  $null = [W]::ShowWindow($n.MainWindowHandle, 9); Check 'A stays down when Taricha is back' 'A'
  $null = [W]::ShowWindow($n.MainWindowHandle, 6); Check 'Taricha is minimized' 'tAB'
  $h.StandardInput.Close(); Start-Sleep 1
  if ([W]::IsIconic($a.MainWindowHandle) -or [W]::IsIconic($b.MainWindowHandle)) { $script:bad++; 'FAIL Taricha closed: the apps are not back on the desktop' } else { 'ok   Taricha closed: the apps are back on the desktop' }
} finally {
  foreach ($p in $h, $n, $a, $b) { if (!$p.HasExited) { $p.Kill() } }
}
exit $script:bad
