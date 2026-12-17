# CI only. Windows PowerShell 5.1, one interactive desktop at 100% scale.
# Only the pet receives mouse input. Never register a key or call a service.
param([Parameter(Mandatory)] [string] $OutDir)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class Desk {
  delegate bool WindowProc(IntPtr hwnd, IntPtr data);
  [DllImport("user32.dll")] static extern bool EnumWindows(WindowProc proc, IntPtr data);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int max);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  public static IntPtr Menu(uint process) {
    IntPtr found = IntPtr.Zero;
    EnumWindows(delegate(IntPtr h, IntPtr ignored) {
      uint pid;
      GetWindowThreadProcessId(h, out pid);
      if (pid != process || !IsWindowVisible(h)) return true;
      var title = new StringBuilder(256);
      GetWindowText(h, title, title.Capacity);
      if (title.ToString() != "\uC548\uB3C4\uBBF8 \u00B7 \uBA54\uB274") return true;
      found = h;
      return false;
    }, IntPtr.Zero);
    return found;
  }
  public static bool CloseMenu(uint process) {
    IntPtr h = Menu(process);
    return h != IntPtr.Zero && PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero);
  }
  public static void Jump(int x, int y) {
    if (!SetCursorPos(x, y)) throw new Exception("No interactive desktop");
    mouse_event(1, 0, 0, 0, UIntPtr.Zero);
  }
  public static void Down() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); }
  public static void Up() { mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
  public static void MovePet(int x, int y) {
    Down();
    try {
      Thread.Sleep(200);
      // Cross the 5 CSS pixel threshold and allow WebView2 to start the native move.
      Jump(x-8, y);
      Thread.Sleep(400);
      for (int i = 1; i <= 30; i++) {
        Jump(x-8-10*i, y-6*i);
        Thread.Sleep(25);
      }
      Thread.Sleep(200);
    } finally { Up(); }
  }
}
"@

$log = Join-Path ([Environment]::GetFolderPath('MyDocuments')) "AndomiSpike\spike-log.txt"
New-Item -ItemType Directory -Force $OutDir | Out-Null
$app = Get-Process -Name andomi-spike-s1s2
if (@($app).Count -ne 1) { throw "Expected one installed trial process" }
$mark = 0
function Lines { Get-Content -Encoding UTF8 $log }
function Since { Lines | Select-Object -Skip $script:mark }
function Mark { $script:mark = @(Lines).Count }
function HasEvent([string] $pattern) { return [bool](Since | Where-Object { $_ -match $pattern }) }
function MenuVisible { return [Desk]::Menu($app.Id) -ne [IntPtr]::Zero }
function Shot([string] $name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  try {
    $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $bmp.Save((Join-Path $OutDir "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  } finally { $g.Dispose(); $bmp.Dispose() }
}
function Check([bool] $ok, [string] $what) {
  if (-not $ok) { Shot "failed"; throw "UI smoke failed: $what" }
  Write-Host "ok: $what"
}
function AwaitCheck([scriptblock] $test, [string] $what) {
  $timer = [Diagnostics.Stopwatch]::StartNew()
  do {
    if (& $test) { Check $true $what; return }
    Start-Sleep -Milliseconds 125
  } while ($timer.ElapsedMilliseconds -lt 12000)
  Check $false $what
}
function Dismiss {
  Mark
  Check ([Desk]::CloseMenu($app.Id)) "request close on the trial menu only"
  AwaitCheck { (-not (MenuVisible)) -and (HasEvent '\[trial\] closed') } "menu destroyed"
}
function ClickPet {
  [Desk]::Down()
  try { Start-Sleep -Milliseconds 90 } finally { [Desk]::Up() }
}

AwaitCheck { (MenuVisible) -and (HasEvent '\[trial\] opened') } "startup menu visible"
Shot "1-start"
$position = Lines | Where-Object { $_ -match '\[mode\] collapsed ' } | Select-Object -Last 1
Check ($position -match 'sprite=\((-?\d+),(-?\d+)\)') "initial sprite position"
$x = [int]$Matches[1]; $y = [int]$Matches[2]
$cx = $x + 45; $cy = $y + 64
Dismiss
[Desk]::Jump(300, 60)
Start-Sleep -Seconds 3
$app.Refresh()
$cpuStart = $app.TotalProcessorTime.TotalMilliseconds
$timer = [Diagnostics.Stopwatch]::StartNew()
Start-Sleep -Seconds 15
$app.Refresh()
$percent = 100 * ($app.TotalProcessorTime.TotalMilliseconds - $cpuStart) / $timer.ElapsedMilliseconds
Write-Host "idle CPU: $percent percent of one core"
Check ($percent -lt 1) "idle CPU below 1 percent"

Mark
[Desk]::Jump($cx, $cy)
AwaitCheck { HasEvent '\[hit\] click-through OFF' } "opaque part of pet accepts input"
Start-Sleep -Milliseconds 1500
Check ((-not (MenuVisible)) -and (-not (HasEvent '\[trial\] opened|\[pet\] click'))) "hover stays closed"
Shot "2-hover"
ClickPet
AwaitCheck { (MenuVisible) -and (HasEvent '\[pet\] click') -and (HasEvent '\[trial\] opened') } "pet click reopens menu"
Start-Sleep -Milliseconds 1800
Shot "3-click"
$first = [Desk]::Menu($app.Id)
Mark
ClickPet
AwaitCheck { HasEvent '\[pet\] click' } "second click reaches pet"
Start-Sleep -Milliseconds 500
Check (([Desk]::Menu($app.Id) -eq $first) -and (-not (HasEvent '\[trial\] opened'))) "one menu reused"
Dismiss

Mark
[Desk]::Jump($cx, $cy)
Start-Sleep -Milliseconds 400
[Desk]::MovePet($cx, $cy)
AwaitCheck { HasEvent 'saved sprite position' } "new position saved"
$saved = Since | Where-Object { $_ -match 'saved sprite position' } | Select-Object -Last 1
Check ($saved -match '\((-?\d+),(-?\d+)\)') "saved coordinates"
$dx = $x - [int]$Matches[1]; $dy = $y - [int]$Matches[2]
Check (($dx -ge 240) -and ($dx -le 325) -and ($dy -ge 140) -and ($dy -le 200)) "pet followed mouse"
Check ((-not (MenuVisible)) -and (-not (HasEvent '\[trial\] opened|\[pet\] click'))) "moving did not open menu"
[Desk]::Jump(300, 60)
AwaitCheck { HasEvent '\[hit\] click-through ON' } "click-through restored"
Shot "4-moved"
Check (-not (Lines | Where-Object { $_ -match [regex]::Escape($env:USERNAME) -or $_ -match '\\Users\\' })) "no user name or path in log"
Check (-not (Lines | Where-Object { $_ -match '\[error\]|\[trial\] open failed' })) "no errors in log"
Write-Host "Click UI smoke passed"
