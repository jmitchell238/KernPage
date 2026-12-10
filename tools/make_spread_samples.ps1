# Spread-side samples (ignore master, delete and move on one side of a two-page spread),
# Publisher 2021 via COM only. Six pages "P1".."P6" with a master text box "M"; in a spread,
# page 1 stands alone on the right, then 2|3 and 4|5 face each other, and 6 is on the left.
# Usage: powershell -File make_spread_samples.ps1 -OutDir samples\gen
param([Parameter(Mandatory = $true)][string]$OutDir)
$ErrorActionPreference = 'Stop'
if (Get-Process MSPUB -ErrorAction SilentlyContinue) { throw 'Publisher is already running; close it first.' }
$OutDir = (Resolve-Path $OutDir).Path
$template = Join-Path $PSScriptRoot '..\samples\blank.pub'
$app = New-Object -ComObject Publisher.Application
function Base($path) {
    Copy-Item $template $path -Force
    $d = $app.Open($path)
    $m = $d.MasterPages(1).Shapes.AddTextbox(1, 72, 720, 144, 36)
    $m.TextFrame.TextRange.Text = 'M'
    $null = $d.Pages.Add(5, 1)
    foreach ($i in 1..6) {
        $b = $d.Pages($i).Shapes.AddTextbox(1, 72, 200, 144, 36)
        $b.TextFrame.TextRange.Text = "P$i"
    }
    $d
}
function Show($d, $name) {
    $o = "$name :"
    foreach ($i in 1..$d.Pages.Count) {
        $p = $d.Pages($i)
        $o += " $($p.Shapes(1).TextFrame.TextRange.Text)[$(if ($p.IgnoreMaster) { 'ignore' } else { 'master' }),$(if ($p.IsLeading) { 'L' } else { 'R' })]"
    }
    $o
}
function Make($name, [scriptblock]$steps) {
    $path = Join-Path $OutDir "$name.pub"
    $d = Base $path
    if ($steps) { & $steps $d }
    $d.Save(); $d.Close()
    $d = $app.Open($path); Show $d $name; $d.Close()
}
try {
    Make 'spread-6p' $null
    # The two-page spread view setting (Document.ViewTwoPageSpread) is saved with the file (spec 4ZA).
    Make 'spread-view-on' { param($d) $d.ViewTwoPageSpread = $true }
    Make 'spread-ignore-left' { param($d) $d.Pages(2).IgnoreMaster = $true }
    Make 'spread-ignore-right' { param($d) $d.Pages(3).IgnoreMaster = $true }
    Make 'spread-ignore-both' { param($d) $d.Pages(2).IgnoreMaster = $true; $d.Pages(3).IgnoreMaster = $true }
    Make 'spread-delete-left' { param($d) $d.Pages(2).Delete() }
    Make 'spread-delete-right' { param($d) $d.Pages(3).Delete() }
    Make 'spread-delete-both' { param($d) $d.Pages(3).Delete(); $d.Pages(2).Delete() }
    # Move the pages of spread 2|3 after page 5 (P5) or before page 1: one page, or both in order.
    # Page.Move(index, after): after = True puts the page after page `index`, False before it.
    Make 'spread-move-right-after5' { param($d) $d.Pages(3).Move(5, $true) }
    Make 'spread-move-left-before1' { param($d) $d.Pages(2).Move(1, $false) }
    Make 'spread-move-both-after5' { param($d) $d.Pages(2).Move(5, $true); $d.Pages(2).Move(5, $true) }
    Make 'spread-move-both-before1' { param($d) $d.Pages(2).Move(1, $false); $d.Pages(3).Move(2, $false) }
} finally { $app.Quit() }
