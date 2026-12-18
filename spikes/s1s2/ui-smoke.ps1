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
using System.Drawing;
using System.Windows.Forms;
// Keep the runner console out of captures without minimizing other windows or
// taking focus from the app. Both app windows should be above this plain form.
public sealed class Backdrop : Form {
  protected override bool ShowWithoutActivation { get { return true; } }
  public Backdrop() {
    FormBorderStyle = FormBorderStyle.None;
    ShowInTaskbar = false;
    StartPosition = FormStartPosition.Manual;
    BackColor = Color.FromArgb(224, 233, 253);
  }
}
public static class Desk {
  delegate bool WindowProc(IntPtr hwnd, IntPtr data);
  [DllImport("user32.dll")] static extern bool EnumWindows(WindowProc proc, IntPtr data);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
  [StructLayout(LayoutKind.Sequential)]
  struct Bounds { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Bounds rect);
  public static Rectangle Rect(IntPtr hwnd) {
    Bounds b;
    if (hwnd == IntPtr.Zero || !GetWindowRect(hwnd, out b)) return Rectangle.Empty;
    return Rectangle.FromLTRB(b.Left, b.Top, b.Right, b.Bottom);
  }
  public static Rectangle Pet(uint process) {
    Rectangle pet = Rectangle.Empty;
    EnumWindows(delegate(IntPtr h, IntPtr ignored) {
      uint pid;
      GetWindowThreadProcessId(h, out pid);
      if (pid != process || !IsWindowVisible(h)) return true;
      Rectangle r = Rect(h);
      if (Math.Abs(r.Width - 91) > 2 || Math.Abs(r.Height - 129) > 2) return true;
      pet = r;
      return false;
    }, IntPtr.Zero);
    return pet;
  }
  public static bool Adjacent(uint process, int x, int y) {
    Rectangle pet = Pet(process), menu = Rect(Menu(process));
    if (pet.X != x || pet.Y != y || pet.IsEmpty || menu.IsEmpty) return false;
    Rectangle work = Screen.PrimaryScreen.WorkingArea;
    if (!work.Contains(pet) || !work.Contains(menu) || menu.IntersectsWith(pet)) return false;
    if (menu.Width < 300 || menu.Height < 300) return false;
    int dx = Math.Max(pet.Left - menu.Right, menu.Left - pet.Right);
    int dy = Math.Max(pet.Top - menu.Bottom, menu.Top - pet.Bottom);
    int cx = pet.Left + pet.Width / 2, cy = pet.Top + pet.Height / 2;
    return (dx >= 0 && dx <= 24 && menu.Top <= cy && cy < menu.Bottom)
        || (dy >= 0 && dy <= 24 && menu.Left <= cx && cx < menu.Right);
  }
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
  $b = [Desk]::Pet($app.Id)
  if ($b.IsEmpty) { return }
  $menu = [Desk]::Rect([Desk]::Menu($app.Id))
  if (-not $menu.IsEmpty) { $b = [System.Drawing.Rectangle]::Union($b, $menu) }
  $b.Inflate(22,22)
  $b.Intersect([System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea)
  if ($b.Width -le 0 -or $b.Height -le 0) { return }
  $backdrop = New-Object Backdrop
  $backdrop.Bounds = $b
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  try {
    $backdrop.Show()
    $backdrop.Refresh()
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 350
    $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $bmp.Save((Join-Path $OutDir "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  } finally { $backdrop.Dispose(); $g.Dispose(); $bmp.Dispose() }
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
$position = Lines | Where-Object { $_ -match '\[mode\] collapsed ' } | Select-Object -Last 1
Check ($position -match 'sprite=\((-?\d+),(-?\d+)\)') "initial sprite position"
$x = [int]$Matches[1]; $y = [int]$Matches[2]
$cx = $x + 45; $cy = $y + 64
AwaitCheck { [Desk]::Adjacent($app.Id, $x, $y) } "startup bubble is adjacent, inside work area and clear of pet"
Shot "1-start"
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
AwaitCheck { [Desk]::Adjacent($app.Id, $x, $y) } "click opens bubble beside unchanged pet"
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
Mark
[Desk]::Jump(($cx - $dx), ($cy - $dy))
AwaitCheck { HasEvent '\[hit\] click-through OFF' } "moved pet accepts input"
ClickPet
AwaitCheck { (HasEvent '\[trial\] opened') -and [Desk]::Adjacent($app.Id, ($x - $dx), ($y - $dy)) } "bubble reopens beside moved pet"
Start-Sleep -Milliseconds 1800
Shot "5-reopened"
Dismiss
Check (-not (Lines | Where-Object { $_ -match [regex]::Escape($env:USERNAME) -or $_ -match '\\Users\\' })) "no user name or path in log"
Check (-not (Lines | Where-Object { $_ -match '\[error\]|\[trial\] open failed' })) "no errors in log"
Write-Host "Bubble UI smoke passed"
