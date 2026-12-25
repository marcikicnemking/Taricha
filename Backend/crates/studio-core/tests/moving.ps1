# While Taricha is moved, the apps inside are never seen at their old place:
# their pictures move with it. On Windows, by hand:
#   powershell -ExecutionPolicy Bypass -File moving.ps1 <window helper .exe>
# It moves small windows of its own, for about 20 seconds. One of them is busy.
param($helper, $title, $x, $busy)
if ($title) {
  Add-Type -A System.Windows.Forms
  $f = New-Object Windows.Forms.Form
  $f.Text = $title; $f.StartPosition = 'Manual'; $f.SetBounds($x, 150, 900, 560)
  if ($busy -eq '1') { $t = New-Object Windows.Forms.Timer; $t.Interval = 40; $t.add_Tick({ Start-Sleep -m 700 }); $t.Start() }
  [Windows.Forms.Application]::Run($f)
  exit
}
Add-Type @'
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public class M {
  struct R { public int L, T, Ri, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  [DllImport("user32.dll")] static extern bool GetLayeredWindowAttributes(IntPtr h, out uint k, out byte a, out uint f);
  [DllImport("user32.dll")] static extern void NotifyWinEvent(uint e, IntPtr h, int o, int c);
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
  static bool Seen(IntPtr h) { uint k, f; byte a; return !GetLayeredWindowAttributes(h, out k, out a, out f) || a > 1; }
  static R At(IntPtr h) { R r; GetWindowRect(h, out r); return r; }
  // Longest time, in ms, that a window was in sight away from its place.
  public static string Move(IntPtr page, IntPtr[] apps) {
    SetProcessDpiAwarenessContext((IntPtr)(-4));
    R p0 = At(page); int n = apps.Length;
    timeBeginPeriod(1);
    int[] dx = new int[n]; double[] worst = new double[n], from = new double[n];
    for (int i = 0; i < n; i++) { dx[i] = At(apps[i]).L - p0.L; from[i] = -1; }
    Stopwatch w = Stopwatch.StartNew(); 
    NotifyWinEvent(0x0A, page, 0, 0); Thread.Sleep(30);
    for (int step = 0; step < 1600; step++) {
      // As fast as a hand: up to 1500 pixels a second, there and back.
      if (step < 200) SetWindowPos(page, IntPtr.Zero, p0.L + (int)(250 * Math.Sin(w.Elapsed.TotalSeconds * 6)), p0.T, 0, 0, 0x4015);
      if (step == 200) { NotifyWinEvent(0x0B, page, 0, 0); }
      int now = At(page).L; double t = w.Elapsed.TotalMilliseconds;
      for (int i = 0; i < n; i++) {
        bool off = Seen(apps[i]) && Math.Abs(At(apps[i]).L - now - dx[i]) > 8;
        if (off && from[i] < 0) from[i] = t;
        if (from[i] >= 0) worst[i] = Math.Max(worst[i], t - from[i]);
        if (!off) from[i] = -1;
      }
      Thread.Sleep(1);
    }
    bool all = true; for (int i = 0; i < n; i++) all &= Seen(apps[i]) && Math.Abs(At(apps[i]).L - At(page).L - dx[i]) <= 1;
    return string.Join(" ", Array.ConvertAll(worst, v => Math.Round(v).ToString())) + (all ? " back" : " lost");
  }
}
'@
$me = $MyInvocation.MyCommand.Path; $all = @()
function Quiet($program, $arguments) {
  $s = New-Object Diagnostics.ProcessStartInfo $program, $arguments
  $s.UseShellExecute = $false; $s.CreateNoWindow = $true; $s.RedirectStandardInput = $s.RedirectStandardOutput = $true
  $p = [Diagnostics.Process]::Start($s); $script:all += $p; $p
}
function Form($title, $x, $busy) {
  $p = Quiet powershell "-NoProfile -ExecutionPolicy Bypass -File `"$me`" form `"$title`" $x $busy"
  for ($i = 0; $i -lt 60 -and $p.MainWindowTitle -ne $title; $i++) { Start-Sleep -m 200; $p.Refresh() }
  $p.MainWindowHandle
}
$bad = 0
try {
  $n = Form 'Taricha test' 100 0; $a = Form 'InsideA' 300 0; $b = Form 'InsideB' 320 1
  $h = Quiet $helper "$($all[0].Id) x"; $null = $h.StandardOutput.ReadLine()
  $h.StandardInput.WriteLine("watch`t880`t520`t1`t0|0|880|520`tA|powershell|InsideA"); $h.StandardInput.Flush()
  $place = "place`t880`t520`t1`t0`tA|powershell|InsideA|0|10|10|400|400|1|0|0|;B|powershell|InsideB|0|430|10|400|400|1|0|0|`t0|0|880|520"
  for ($k = 0; $k -lt 60; $k++) { $h.StandardInput.WriteLine($place); $h.StandardInput.Flush(); Start-Sleep -m 100 }
  foreach ($k in 1..3) {
    $r = [M]::Move($n, @($a, $b)); $t = $r.Split(' ')
    $ok = [int]$t[0] -le 20 -and [int]$t[1] -le 20 -and $t[2] -eq 'back'; if (!$ok) { $bad++ }
    "$(if ($ok) { 'ok  ' } else { 'FAIL' }) seen at the old place: $($t[0]) ms, the busy app $($t[1]) ms; afterwards: $($t[2])"
    Start-Sleep -m 1500
  }
} finally { foreach ($p in $all) { if (!$p.HasExited) { $p.Kill() } } }
exit $bad
