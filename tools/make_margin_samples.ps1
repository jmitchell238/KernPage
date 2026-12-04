# Text-inset (margin) samples, Publisher 2021 via COM only. Usage: powershell -File make_margin_samples.ps1 -OutDir samples\gen
param([Parameter(Mandatory = $true)][string]$OutDir)
$ErrorActionPreference = 'Stop'
if (Get-Process MSPUB -ErrorAction SilentlyContinue) { throw 'Publisher is already running; close it first.' }
$OutDir = (Resolve-Path $OutDir).Path
$template = Join-Path $PSScriptRoot '..\samples\blank.pub'
$app = New-Object -ComObject Publisher.Application
$report = @()
function Make($name, $kind, $m) {
    $path = Join-Path $OutDir "$name.pub"
    Copy-Item $template $path -Force
    $d = $app.Open($path); $pg = $d.Pages(1)
    if ($kind -eq 'box') { $s = $pg.Shapes.AddTextbox(1, 72, 72, 216, 72); $s.TextFrame.TextRange.Text = 'Word' }
    elseif ($kind -eq 'shape') { $s = $pg.Shapes.AddShape(1, 72, 72, 216, 72); $s.TextFrame.TextRange.Text = 'Word' }
    else { $s = $pg.Shapes.AddTable(1, 1, 72, 72, 216, 72); $s.Table.Rows(1).Cells(1).TextRange.Text = 'Word' }
    $tf = $s.TextFrame; if ($kind -eq 'table') { $tf = $s.Table.Rows(1).Cells(1) }
    if ($m) { $tf.MarginLeft = [single]$m[0]; $tf.MarginTop = [single]$m[1]; $tf.MarginRight = [single]$m[2]; $tf.MarginBottom = [single]$m[3] }
    Write-Host "saving $name"; $d.Save(); $d.Close()
    $d = $app.Open($path); $s = $d.Pages(1).Shapes(1)
    $tf = $s.TextFrame; if ($kind -eq 'table') { $tf = $s.Table.Rows(1).Cells(1) }
    $script:report += "$name L=$($tf.MarginLeft) T=$($tf.MarginTop) R=$($tf.MarginRight) B=$($tf.MarginBottom)"
    $d.Close()
}
try {
    Make 'tb-margins-default' 'box' $null
    Make 'tb-margins-all' 'box' @(7.2, 14.4, 21.6, 28.8)      # 0.1 / 0.2 / 0.3 / 0.4 in
    Make 'tb-margins-left' 'box' @(7.2, 2.88, 2.88, 2.88)     # only left changed from default 0.04 in
    Make 'tb-margins-zero' 'box' @(0, 0, 0, 0)
    Make 'tb-margins-escher-defaults' 'box' @(7.2, 3.6, 7.2, 3.6)   # 0.1 / 0.05 / 0.1 / 0.05 in: the Escher defaults (91440 / 45720 EMU)
    Make 'shape-margins-all' 'shape' @(7.2, 14.4, 21.6, 28.8)
    Make 'table-margins-default' 'table' $null
    Make 'table-margins-all' 'table' @(7.2, 14.4, 21.6, 28.8)
} finally { $app.Quit() }
$report




