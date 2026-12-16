<#
  CI only. Drives the installed spike with real mouse input and a real OLE file drag on the
  runner desktop (100 % scale, one monitor), then checks spike-log.txt.
  Needs Windows PowerShell 5.1 (STA, WinForms). Other scales are covered by logic.rs tests.
#>
param([Parameter(Mandatory)] [string] $OutDir)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @"
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms;
public static class Desk {
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  public static volatile int SinkDrops, SinkClicks, DragsStarted, DragsDone; public static volatile string Effect = "";
  public static DragDropEffects Offer = DragDropEffects.Copy | DragDropEffects.Move | DragDropEffects.Link;
  static Form sink; static string file;
  public static void Start(string path) {
    file = path;
    var t = new Thread(() => {
      var r = Screen.PrimaryScreen.WorkingArea;
      // Stands in for the desktop: covers everything below the topmost pet window.
      sink = new Form { FormBorderStyle = FormBorderStyle.None, StartPosition = FormStartPosition.Manual, Bounds = r, AllowDrop = true, BackColor = Color.SteelBlue, ShowInTaskbar = false };
      sink.DragEnter += (s, e) => e.Effect = DragDropEffects.Copy;
      sink.DragDrop += (s, e) => SinkDrops++;
      sink.MouseClick += (s, e) => SinkClicks++;
      var src = new Panel { Bounds = new Rectangle(10, 10, 60, 60), BackColor = Color.Gold };
      src.MouseDown += (s, e) => {
        var d = new DataObject(DataFormats.FileDrop, new[] { file });
        DragsStarted++;
        var result = src.DoDragDrop(d, Offer);
        // What a simple drag source does: the target says it moved the file, so delete ours.
        if ((result & DragDropEffects.Move) != 0) System.IO.File.Delete(file);
        Effect = result.ToString();
        DragsDone++;
      };
      sink.Controls.Add(src);
      Application.Run(sink);
    });
    t.SetApartmentState(ApartmentState.STA); t.IsBackground = true; t.Start();
    Thread.Sleep(1500);
  }
  static Point at;
  public static void Jump(int x, int y) { at = new Point(x, y); SetCursorPos(x, y); mouse_event(1, 0, 0, 0, UIntPtr.Zero); }
  public static void Glide(int x, int y) {
    var a = at; const int n = 25;
    for (int i = 1; i <= n; i++) { Jump(a.X + (x - a.X) * i / n, a.Y + (y - a.Y) * i / n); Thread.Sleep(20); }
  }
  // A hand is never perfectly still, and OLE looks for a new target only when the mouse moves.
  public static void Hover(int ms) {
    var a = at; var end = DateTime.UtcNow.AddMilliseconds(ms);
    for (int i = 0; DateTime.UtcNow < end; i++) { Jump(a.X + i % 2, a.Y); Thread.Sleep(30); }
    Jump(a.X, a.Y);
  }
  public static void Down() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); }
  public static void Up() { mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
}
"@

$log = Join-Path ([Environment]::GetFolderPath('MyDocuments')) "AndomiSpike\spike-log.txt"
New-Item -ItemType Directory -Force $OutDir | Out-Null
$work = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$mark = 0

function Lines { @(Get-Content -Encoding UTF8 $log) }
function Since { @(Lines | Select-Object -Skip $script:mark) }
function Mark { $script:mark = (Lines).Count }
function Check([bool] $ok, [string] $what) {
  if (-not $ok) { Shot "failed"; Since | ForEach-Object { Write-Host "    $_" }; throw "UI smoke failed: $what" }
  Write-Host "ok: $what"
}
function Shot([string] $name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $bmp.Save((Join-Path $OutDir "$name.png")); $g.Dispose(); $bmp.Dispose()
}
function LastMode([string] $mode) {
  $l = Since | Where-Object { $_ -match "\[mode\] $mode " } | Select-Object -Last 1
  if (-not $l) { return $null }
  $r = @{ line = $l }
  foreach ($k in "sprite", "menu") { if ($l -match "$k=\((-?\d+),(-?\d+)\)") { $r[$k] = @([int]$Matches[1], [int]$Matches[2]) } }
  return $r
}

$file = Join-Path $env:TEMP "andomi-smoke-drop.txt"
Set-Content $file "smoke"
[Desk]::Start($file)

# Start position comes from the last placement in the log.
$home0 = (LastMode "collapsed").sprite
if (-not $home0) { throw "no start position in the log" }
$cx = $home0[0] + 45; $cy = $home0[1] + 64
Shot "1-start"

# CPU of the app itself (not WebView2) with the mouse untouched, then moving far away.
function Cpu([string] $what, [int] $ms, [scriptblock] $body) {
  $p = Get-Process andomi-spike-s1s2; $t = $p.TotalProcessorTime.TotalMilliseconds; $w = [Diagnostics.Stopwatch]::StartNew()
  & $body $ms
  $p.Refresh(); $pct = 100 * ($p.TotalProcessorTime.TotalMilliseconds - $t) / $w.ElapsedMilliseconds
  Write-Host ("    CPU {0}: {1:N2} % of one core" -f $what, $pct)
  return $pct
}
[Desk]::Jump(300, 60); Start-Sleep -Seconds 3
Check ((Cpu "idle" 15000 { param($ms) Start-Sleep -Milliseconds $ms }) -lt 1) "idle CPU is below 1 %"
$null = Cpu "mouse moving elsewhere" 10000 { param($ms) [Desk]::Hover($ms) }

# H1 / M3: open by hover at the default corner, close, three times.
foreach ($i in 1..3) {
  Mark; [Desk]::Jump($cx, $cy); Start-Sleep -Milliseconds 1500
  $open = LastMode "expanded"
  Check ($null -ne $open) "hover opens the menu ($i)"
  if ($i -eq 1) {
    Shot "2-open"
    $m = $open.menu
    Check (($m[0] -ge $work.Left) -and ($m[1] -ge $work.Top) -and ($m[0] + 480 -le $work.Right) -and ($m[1] + 200 -le $work.Bottom)) "H1: menu at ($m) is inside work area $work"
    Check ([bool](Since | Where-Object { $_ -match "card layout matches" })) "page layout matches the hit test"
  }
  Check (($open.sprite -join ",") -eq ($home0 -join ",")) "sprite did not move on open"
  Mark; [Desk]::Jump(300, 60); Start-Sleep -Milliseconds 2500
  $closed = LastMode "collapsed"
  Check (($null -ne $closed) -and (($closed.sprite -join ",") -eq ($home0 -join ","))) "M3: sprite back at ($home0) after close"
}

function WaitForDrag([int] $before) {
  $timer = [Diagnostics.Stopwatch]::StartNew()
  while ([Desk]::DragsStarted -eq $before -and $timer.ElapsedMilliseconds -lt 2000) {
    [Desk]::Hover(30)
  }
  Check (([Desk]::DragsStarted -eq $before + 1) -and ([Desk]::DragsDone -eq $before)) "OLE file drag started"
}
function DragTo([scriptblock] $body) {
  Set-Content $file "smoke"
  $n = [Desk]::DragsDone
  [Desk]::Jump(40, 40); Start-Sleep -Milliseconds 300
  [Desk]::Down(); [Desk]::Hover(200)
  try {
    WaitForDrag $n
    [Desk]::Glide($cx, $cy); [Desk]::Hover(1000)
    Check ($null -ne (LastMode "expanded")) "S1: dragging a file onto the character opens the menu"
    & $body
  } finally { [Desk]::Up() }
  DragEnded $n
}
function DragEnded([int] $before) {
  Start-Sleep -Milliseconds 700
  if ([Desk]::DragsDone -ne $before + 1) { throw "the OLE drag did not run" }
  Write-Host "    source offered $([Desk]::Offer), got back: $([Desk]::Effect); its file exists: $(Test-Path $file)"
}
function CheckSource([string] $effect, [string] $what) {
  Check ([Desk]::Effect -eq $effect) "N1: $what returns exactly $effect"
  Check (Test-Path $file) "N1: $what leaves the file of a move-deleting source alone"
}
function CloseMenu { [Desk]::Jump(300, 60); Start-Sleep -Milliseconds 2500; Mark }
function CardX($m, [int] $i) { $m[0] + 8 + 118 * $i + 55 }

# N1: drop on a card.
Mark
DragTo { $m = (LastMode "expanded").menu; [Desk]::Glide((CardX $m 2), ($m[1] + 130)); [Desk]::Hover(500); Shot "3-drag-card" }
CheckSource "Copy" "a drop on a card"
$s = Since
Check ([bool]($s | Where-Object { $_ -match "\[drag\] over .*card=pdf-split" })) "S1: drag over card 3 is reported as pdf-split"
Check ([bool]($s | Where-Object { $_ -match "\[drag\] drop .*card=pdf-split files=1 \(txt 1\)" })) "S1: drop on card 3 is reported as pdf-split"
CloseMenu

# H2: hold and drop in the gap between cards 2 and 3.
DragTo {
  $m = (LastMode "expanded").menu
  [Desk]::Glide(($m[0] + 8 + 118 * 2 - 4), ($m[1] + 130)); [Desk]::Hover(1000); Shot "4-drag-gap"
}
CheckSource "None" "a drop in the gap"
$s = Since
Check ([bool]($s | Where-Object { $_ -match "\[drag\] refused .*card=none" })) "H2: drop in the gap arrives here and is refused"
Check ([Desk]::SinkDrops -eq 0) "H2: nothing fell through to the window below"
Check ([bool]($s | Where-Object { $_ -match "session end" })) "drag session ended"

# Click-through is back right after the drag: the same gap now lets a click through.
$clicks = [Desk]::SinkClicks
[Desk]::Down(); Start-Sleep -Milliseconds 50; [Desk]::Up(); Start-Sleep -Milliseconds 300
Check ([Desk]::SinkClicks -eq $clicks + 1) "click in the gap reaches the window below after the drag"
CloseMenu

# N1: a source that only moves or links is refused on the character and tells the app nothing.
[Desk]::Offer = "Move, Link"
$n = [Desk]::DragsDone
[Desk]::Jump(40, 40); Start-Sleep -Milliseconds 300; [Desk]::Down(); [Desk]::Hover(200)
[Desk]::Glide($cx, $cy); [Desk]::Hover(600); [Desk]::Up(); DragEnded $n
CheckSource "None" "a source that does not allow copying"
Check (-not (Since | Where-Object { $_ -match "\[drag\] (enter|drop)" })) "N1: move-only source is ignored"
[Desk]::Offer = "Copy, Move, Link"
CloseMenu

# N2: fling a file onto the character and let go at once, before any card is open.
foreach ($i in 1..12) {
  $n = [Desk]::DragsDone
  [Desk]::Jump(40, 40); Start-Sleep -Milliseconds (400 + 23 * $i)
  [Desk]::Down(); [Desk]::Hover(250); WaitForDrag $n
  [Desk]::Jump($cx, $cy); Start-Sleep -Milliseconds 15; [Desk]::Up(); DragEnded $n
  Check ([Desk]::SinkDrops -eq 0) "N2: quick drop $i did not fall through to the window below"
  CheckSource "None" "quick drop $i"
  CloseMenu
}

# Drag in, out again, release elsewhere: the session must end and the menu must close.
DragTo { [Desk]::Glide(300, 60); [Desk]::Hover(300) }
Start-Sleep -Milliseconds 2000
Check ([Desk]::SinkDrops -eq 1) "the drop elsewhere reached the other window"
Check ([bool](Since | Where-Object { $_ -match "session end" })) "session ended after leaving"
Check ((LastMode "collapsed").sprite[0] -eq $home0[0]) "menu closed, sprite in place"

# M7 / S2: grab the character at once and move it; the menu must not open meanwhile.
Mark; [Desk]::Jump($cx, $cy); Start-Sleep -Milliseconds 280; [Desk]::Down(); Start-Sleep -Milliseconds 800
[Desk]::Glide($cx - 300, $cy - 200); Start-Sleep -Milliseconds 300
Check ($null -eq (LastMode "expanded")) "M7: menu stays closed while the button is down"
[Desk]::Up(); Start-Sleep -Milliseconds 100; [Desk]::Jump(300, 60); Start-Sleep -Milliseconds 1500
$saved = Since | Where-Object { $_ -match "saved sprite position" } | Select-Object -Last 1
Write-Host "    $saved (started at $home0)"
Check (($saved -match "\((-?\d+),(-?\d+)\)") -and ([math]::Abs([int]$Matches[1] - ($home0[0] - 300)) -le 8) -and ([math]::Abs([int]$Matches[2] - ($home0[1] - 200)) -le 8)) "S2: character moved with the mouse"
Shot "5-moved"

# M4
Check (-not (Lines | Where-Object { $_ -match [regex]::Escape($env:USERNAME) -or $_ -match "\\Users\\" -or $_ -match "andomi-smoke-drop" })) "M4: no user name, folder or file name in the log"
Check (-not (Lines | Where-Object { $_ -match "\[(page:)?error\]" })) "no errors in the log"
Remove-Item $file
Write-Host "UI smoke passed"
