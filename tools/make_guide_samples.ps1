# Ruler guide samples, Publisher 2021 via COM only. Usage: powershell -File make_guide_samples.ps1 -OutDir samples\gen
param([Parameter(Mandatory = $true)][string]$OutDir)
$ErrorActionPreference = 'Stop'
if (Get-Process MSPUB -ErrorAction SilentlyContinue) { throw 'Publisher is already running; close it first.' }
$OutDir = (Resolve-Path $OutDir).Path
$template = Join-Path $PSScriptRoot '..\samples\blank.pub'
$app = New-Object -ComObject Publisher.Application
# Type 1 = a line at x (position limited to 0..page width), type 2 = a line at y (0..page height); found by probing the limits; positions in points.
function Make($name, [scriptblock]$set) {
    $path = Join-Path $OutDir "$name.pub"
    Copy-Item $template $path -Force
    $d = $app.Open($path)
    if ($set) { & $set $d }
    $d.Save(); $d.Close()
    $d = $app.Open($path)
    $out = "$name"
    $surfaces = @(); foreach ($i in 1..$d.Pages.Count) { $surfaces += ,@("p$i", $d.Pages($i)) }
    foreach ($i in 1..$d.MasterPages.Count) { $surfaces += ,@("m$i", $d.MasterPages($i)) }
    foreach ($s in $surfaces) {
        $g = $s[1].RulerGuides
        $out += " | $($s[0]) n=$($g.Count)"
        for ($j = 1; $j -le $g.Count; $j++) { $x = $g.Item($j); $out += " [type=$($x.Type) pos=$($x.Position)]" }
    }
    $out
    $d.Close()
}
try {
    Make 'guide-none' $null
    Make 'guide-type1' { param($d) [void]$d.Pages(1).RulerGuides.Add(144, 1) }
    Make 'guide-type2' { param($d) [void]$d.Pages(1).RulerGuides.Add(216, 2) }
    Make 'guide-edges' { param($d) $g = $d.Pages(1).RulerGuides; [void]$g.Add(0, 1); [void]$g.Add(612, 1); [void]$g.Add(792, 2) }
    Make 'guide-order' { param($d) $g = $d.Pages(1).RulerGuides; [void]$g.Add(500, 2); [void]$g.Add(300, 1); [void]$g.Add(100, 1); [void]$g.Add(200, 2); [void]$g.Add(200, 1) }
    Make 'guide-multi' { param($d) $g = $d.Pages(1).RulerGuides
        [void]$g.Add(100, 1); [void]$g.Add(250.5, 1); [void]$g.Add(400, 1)
        [void]$g.Add(50, 2); [void]$g.Add(300, 2) }
    Make 'guide-master' { param($d) $g = $d.MasterPages(1).RulerGuides; [void]$g.Add(72, 1); [void]$g.Add(180, 2) }
    Make 'guide-page2' { param($d) [void]$d.Pages.Add(1, 1); [void]$d.Pages(2).RulerGuides.Add(288, 1); [void]$d.Pages(2).RulerGuides.Add(144, 2) }
    # A guide added then deleted before saving, and one moved.
    Make 'guide-deleted' { param($d) $g = $d.Pages(1).RulerGuides; [void]$g.Add(100, 1); [void]$g.Add(200, 2); $g.Item(1).Delete() }
    Make 'guide-moved' { param($d) $g = $d.Pages(1).RulerGuides; [void]$g.Add(100, 1); $g.Item(1).Position = 300 }
} finally { $app.Quit() }
