# An app that is put Inside goes inside, also when its window hides for a
# moment, makes way for another one, or is opened again later. On Windows, by hand:
#   powershell -ExecutionPolicy Bypass -File inside.ps1 <window helper .exe>
# It uses small windows of its own, for about two minutes.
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
  public struct P { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out P p);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint f);
  [DllImport("user32.dll")] public static extern void NotifyWinEvent(uint e, IntPtr h, int o, int c);
}
'@
$me = $MyInvocation.MyCommand.Path
$all = @()
function Quiet($program, $arguments) {
  $s = New-Object Diagnostics.ProcessStartInfo $program, $arguments
  $s.UseShellExecute = $false; $s.CreateNoWindow = $true
  $s.RedirectStandardInput = $s.RedirectStandardOutput = $true
  $p = [Diagnostics.Process]::Start($s)
  $script:all += $p
  $p
}
# Its window, once it is there. The helper goes on looking meanwhile.
function Form($title) {
  $p = Quiet powershell "-NoProfile -ExecutionPolicy Bypass -File `"$me`" form `"$title`" 300 200"
  for ($i = 0; $i -lt 100 -and $p.MainWindowTitle -ne $title; $i++) { if ($h) { $null = Look 1 } else { Start-Sleep -m 100 }; $p.Refresh() }
  $p.MainWindowHandle
}
# Asks the helper for this long; answers with the window that is inside, or 0.
function Look($rounds) {
  for ($k = 0; $k -lt $rounds; $k++) {
    $h.StandardInput.WriteLine("place`t880`t520`t1`t0`tA|powershell|$app|0|10|10|400|400|$show|$fresh|0||$pick`t0|0|880|520"); $h.StandardInput.Flush()
    do { $line = $h.StandardOutput.ReadLine() } until ($null -eq $line -or $line -like "ok`t*")
    Start-Sleep -m 100
  }
  [long]($line.Split("`t")[1].Split(',')[1])
}
$bad = 0
function Check($what, $want) {
  $now = Look 15
  $ok = $now -eq [long]$want
  if (!$ok) { $script:bad++ }
  "$(if ($ok) { 'ok  ' } else { 'FAIL' }) $what"
}
$show = 0; $fresh = 0; $pick = 0
# Its answer to one request, and the first line that starts like this.
function Ask($request, $like) {
  $h.StandardInput.WriteLine($request); $h.StandardInput.Flush()
  do { $line = $h.StandardOutput.ReadLine() } until ($null -eq $line -or $line -like $like)
  $line
}
# As when the user drags it by its title bar and lets it go here.
function Drag($w, $dx) {
  $null = [W]::SetWindowPos($w, 0, 300, 200, 900, 560, 0x14); [W]::NotifyWinEvent(0x0A, $w, 0, 0); Start-Sleep -m 400
  $null = [W]::SetWindowPos($w, 0, 300 + $dx, 230, 900, 560, 0x14); [W]::NotifyWinEvent(0x0B, $w, 0, 0); Start-Sleep -m 400
}
function Say($what, $ok) { if (!$ok) { $script:bad++ }; "$(if ($ok) { 'ok  ' } else { 'FAIL' }) $what" }
try {
  $null = Form 'Taricha test'
  $h = Quiet $helper "$($all[0].Id) x"
  $null = $h.StandardOutput.ReadLine()

  $app = 'HideApp'; $show++
  $w = Form 'HideApp'; Check 'an app that opens goes inside' $w
  $null = Look 60
  $null = [W]::ShowWindow($w, 0); $null = Look 10; $null = [W]::ShowWindow($w, 5)
  Check 'its window hides for a second and comes back inside' $w
  $all[-1].Kill()

  $app = 'StartApp'; $show++
  $w = Form 'StartApp welcome'; Check 'a start screen goes inside' $w; $screen = $all[-1]
  $main = Form 'StartApp main'; $null = Look 60
  $screen.Kill()
  Check 'the start screen closes: the real window behind it goes inside' $main
  $all[-1].Kill()

  $app = 'LaterApp'; $show++
  $w = Form 'LaterApp'; Check 'an app is open inside' $w; $null = Look 30
  $all[-1].Kill(); $null = Look 230
  $w = Form 'LaterApp'
  Check 'closed, and opened again half a minute later: inside again' $w
  $all[-1].Kill()

  $app = 'NoneApp'
  $there = Form 'TwoApp outside'; $app = 'TwoApp'; $show++; $fresh = 1; $null = Look 5
  $w = Form 'TwoApp inside'; Check 'one more window goes inside, not the one that was there' $w; $null = Look 60
  $all[-1].Kill()
  Check 'it closes: the one on the desktop stays there' 0
  $all[-2].Kill()

  $null = [W]::SetProcessDpiAwarenessContext(-4)
  $app = 'NoneApp'; $fresh = 0; $show++; $null = Look 3
  $one = Form 'DragApp one'; $two = Form 'DragApp two'
  $c = New-Object W+P; $null = [W]::GetCursorPos([ref]$c)
  $watch = { param($room) "watch`t880`t520`t1`t$room`tdrag|powershell|DragApp" }
  $null = [W]::SetWindowPos($all[0].MainWindowHandle, -1, $c.X - 400, $c.Y - 250, 900, 560, 0x10)
  $line = Ask (& $watch '0|0|880|520') "ok`t*"
  Say 'both windows on the desktop are listed' ($line -like "*drag,$one,*" -and $line -like "*drag,$two,*")
  Start-Sleep -m 600; Drag $one 40
  $h.StandardInput.WriteLine('nothing'); $h.StandardInput.Flush()
  $said = ''; do { $line = $h.StandardOutput.ReadLine(); $said += "$line;" } until ($line -like 'error*')
  Say 'let go over the workspace: it is told, with this window' ($said -like "*dropped`tdrag`t$one`t*")
  Drag $one 0
  $null = Ask (& $watch '0|0|1|1') "ok`t*"; Drag $one 40
  $h.StandardInput.WriteLine('nothing'); $h.StandardInput.Flush()
  $said = ''; do { $line = $h.StandardOutput.ReadLine(); $said += "$line;" } until ($line -like 'error*')
  Say 'let go beside the workspace: nothing is asked' ($said -notlike '*dropped*')
  $app = 'DragApp'; $pick = $one; $show++
  Check 'the picked one goes inside, not the one used last' $one
  $app = 'OtherApp'; $pick = $two; $show++; $null = [W]::ShowWindow($one, 0); $null = Look 5
  Check 'a window of another app is never taken' 0
} finally {
  foreach ($p in $all) { if (!$p.HasExited) { $p.Kill() } }
}
exit $bad
