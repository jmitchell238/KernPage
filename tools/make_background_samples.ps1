# Page background samples, Publisher 2021 via COM only. Usage: powershell -File make_background_samples.ps1 -OutDir samples\gen
param([Parameter(Mandatory = $true)][string]$OutDir)
$ErrorActionPreference = 'Stop'
if (Get-Process MSPUB -ErrorAction SilentlyContinue) { throw 'Publisher is already running; close it first.' }
$OutDir = (Resolve-Path $OutDir).Path
$template = Join-Path $PSScriptRoot '..\samples\blank.pub'
# Our own 4x4 picture (red, green, blue, white quarters) for the picture and texture samples.
Add-Type -AssemblyName System.Drawing
$pic = Join-Path $env:TEMP 'kernpage-bg-quarters.png'
$bmp = New-Object System.Drawing.Bitmap 4, 4
foreach ($x in 0..3) { foreach ($y in 0..3) {
    $c = if ($x -lt 2 -and $y -lt 2) { 'Red' } elseif ($y -lt 2) { 'Lime' } elseif ($x -lt 2) { 'Blue' } else { 'White' }
    $bmp.SetPixel($x, $y, [System.Drawing.Color]::FromName($c)) } }
$bmp.Save($pic, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
$app = New-Object -ComObject Publisher.Application
function Make($name, [scriptblock]$set, [switch]$Master) {
    $path = Join-Path $OutDir "$name.pub"
    Copy-Item $template $path -Force
    $d = $app.Open($path)
    $p = if ($Master) { $d.MasterPages(1) } else { $d.Pages(1) }
    if ($set) { $p.Background.Create(); & $set $p.Background.Fill }
    $d.Save(); $d.Close()
    $d = $app.Open($path)
    $p = if ($Master) { $d.MasterPages(1) } else { $d.Pages(1) }
    $b = $p.Background
    $out = "$name exists=$($b.Exists)"
    if ($b.Exists) {
        $f = $b.Fill
        $out += " type=$($f.Type) fore=$('{0:X6}' -f $f.ForeColor.RGB) back=$('{0:X6}' -f $f.BackColor.RGB) transp=$($f.Transparency)"
        try { $out += " gstyle=$($f.GradientStyle) gvar=$($f.GradientVariant) gdeg=$($f.GradientDegree)" } catch {}
        try { $out += " pattern=$($f.Pattern)" } catch {}
        try { $out += " tex=$($f.TextureType)" } catch {}
    }
    $out
    $d.Close()
}
try {
    Make 'bg-none' $null
    Make 'bg-solid-red' { param($f) $f.Solid(); $f.ForeColor.RGB = 0x0000FF }          # RGB is BGR: red
    Make 'bg-solid-blue' { param($f) $f.Solid(); $f.ForeColor.RGB = 0xC07020 }         # #2070C0
    Make 'bg-solid-scheme' { param($f) $f.Solid(); $f.ForeColor.SchemeColor = 2 }      # accent 1
    Make 'bg-solid-transp' { param($f) $f.Solid(); $f.ForeColor.RGB = 0x00FF00; $f.Transparency = 0.5 }
    Make 'bg-gradient-horiz' { param($f) $f.TwoColorGradient(1, 1); $f.ForeColor.RGB = 0x0000FF; $f.BackColor.RGB = 0xFF0000 }
    Make 'bg-gradient-vert' { param($f) $f.TwoColorGradient(2, 1); $f.ForeColor.RGB = 0x00FFFF; $f.BackColor.RGB = 0xFF00FF }
    Make 'bg-pattern' { param($f) $f.Patterned(1); $f.ForeColor.RGB = 0x000000; $f.BackColor.RGB = 0xFFFFFF }  # 5%
    Make 'bg-picture' { param($f) $f.UserPicture($pic) }
    Make 'bg-texture' { param($f) $f.UserTextured($pic) }
    Make 'bg-master-solid' { param($f) $f.Solid(); $f.ForeColor.RGB = 0x80FFFF } -Master  # light yellow
    # Two pages with their own backgrounds; then a master background with page 1 overriding it.
    foreach ($case in 'bg-two-pages', 'bg-master-and-page') {
        $path = Join-Path $OutDir "$case.pub"; Copy-Item $template $path -Force
        $d = $app.Open($path); [void]$d.Pages.Add(1, 1)
        if ($case -eq 'bg-two-pages') {
            $d.Pages(1).Background.Create(); $d.Pages(1).Background.Fill.Solid(); $d.Pages(1).Background.Fill.ForeColor.RGB = 0x0000FF
            $d.Pages(2).Background.Create(); $d.Pages(2).Background.Fill.Solid(); $d.Pages(2).Background.Fill.ForeColor.RGB = 0xFF0000
        } else {
            $m = $d.MasterPages(1).Background; $m.Create(); $m.Fill.Solid(); $m.Fill.ForeColor.RGB = 0x80FFFF
            $d.Pages(1).Background.Create(); $d.Pages(1).Background.Fill.Solid(); $d.Pages(1).Background.Fill.ForeColor.RGB = 0x0000FF
        }
        $d.Save(); $d.Close(); $d = $app.Open($path)
        $o = "$case"; foreach ($i in 1, 2) { $b = $d.Pages($i).Background; $o += " | p$i exists=$($b.Exists)"; if ($b.Exists) { $o += " fore=$('{0:X6}' -f $b.Fill.ForeColor.RGB)" } }
        $b = $d.MasterPages(1).Background; $o += " | master exists=$($b.Exists)"; $o; $d.Close()
    }
    # A page with a background, duplicated (Page.Duplicate) after a save: solid, then picture.
    foreach ($case in 'bg-dup-solid', 'bg-dup-picture') {
        $path = Join-Path $OutDir "$case.pub"; Copy-Item $template $path -Force
        $d = $app.Open($path); $b = $d.Pages(1).Background; $b.Create()
        if ($case -eq 'bg-dup-solid') { $b.Fill.Solid(); $b.Fill.ForeColor.RGB = 0x0000FF } else { $b.Fill.UserPicture($pic) }
        $d.Save(); $d.Close(); $d = $app.Open($path); [void]$d.Pages(1).Duplicate(); $d.Save(); $d.Close()
        $d = $app.Open($path); $o = "$case pages=$($d.Pages.Count)"
        foreach ($i in 1..$d.Pages.Count) { $b = $d.Pages($i).Background; $o += " | p$i exists=$($b.Exists)"; if ($b.Exists) { $o += " type=$($b.Fill.Type)" } }
        $o; $d.Close()
    }
    # A background that was saved, then removed and saved again.
    $path = Join-Path $OutDir 'bg-removed.pub'; Copy-Item $template $path -Force
    $d = $app.Open($path); $b = $d.Pages(1).Background; $b.Create(); $b.Fill.Solid(); $b.Fill.ForeColor.RGB = 0x0000FF; $d.Save(); $d.Close()
    $d = $app.Open($path); $d.Pages(1).Background.Delete(); $d.Save(); $d.Close()
    $d = $app.Open($path); "bg-removed exists=$($d.Pages(1).Background.Exists)"; $d.Close()
    # Control: an ordinary page-sized red rectangle, not a background.
    $path = Join-Path $OutDir 'bg-control-rect.pub'; Copy-Item $template $path -Force
    $d = $app.Open($path); $s = $d.Pages(1).Shapes.AddShape(1, 0, 0, $d.PageSetup.PageWidth, $d.PageSetup.PageHeight)
    $s.Fill.Solid(); $s.Fill.ForeColor.RGB = 0x0000FF; $s.Line.Visible = 0; $d.Save(); $d.Close(); 'bg-control-rect'
} finally { $app.Quit(); Remove-Item $pic -ErrorAction SilentlyContinue }
