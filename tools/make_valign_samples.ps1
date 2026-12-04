# Vertical text alignment samples, Publisher 2021 via COM only. Usage: powershell -File make_valign_samples.ps1 -OutDir samples\gen
param([Parameter(Mandatory = $true)][string]$OutDir)
$ErrorActionPreference = 'Stop'
if (Get-Process MSPUB -ErrorAction SilentlyContinue) { throw 'Publisher is already running; close it first.' }
$OutDir = (Resolve-Path $OutDir).Path
$template = Join-Path $PSScriptRoot '..\samples\blank.pub'
$app = New-Object -ComObject Publisher.Application
$report = @()
function Make($name, $kind, $v) {
    $path = Join-Path $OutDir "$name.pub"
    Copy-Item $template $path -Force
    $d = $app.Open($path); $pg = $d.Pages(1)
    if ($kind -eq 'box') { $s = $pg.Shapes.AddTextbox(1, 72, 72, 216, 144); $s.TextFrame.TextRange.Text = 'Word' }
    elseif ($kind -eq 'shape') { $s = $pg.Shapes.AddShape(1, 72, 72, 216, 144); $s.TextFrame.TextRange.Text = 'Word' }
    else { $s = $pg.Shapes.AddTable(1, 1, 72, 72, 216, 144); $s.Table.Rows(1).Cells(1).TextRange.Text = 'Word' }
    $tf = $s.TextFrame; if ($kind -eq 'table') { $tf = $s.Table.Rows(1).Cells(1) }
    $before = $tf.VerticalTextAlignment
    if ($v -is [array]) { $tf.VerticalTextAlignment = $v[0]; $d.Save(); $tf.VerticalTextAlignment = $v[1] }
    elseif ($null -ne $v) { $tf.VerticalTextAlignment = $v }
    Write-Host "saving $name"; $d.Save(); $d.Close()
    $d = $app.Open($path); $s = $d.Pages(1).Shapes(1)
    $tf = $s.TextFrame; if ($kind -eq 'table') { $tf = $s.Table.Rows(1).Cells(1) }
    $line = "$name before=$before after=$($tf.VerticalTextAlignment)"; Write-Host $line; $script:report += $line
    $d.Close()
}
try {
    Make 'tb-valign-default' 'box' $null
    Make 'tb-valign-top' 'box' 0
    Make 'tb-valign-center' 'box' 1
    Make 'tb-valign-bottom' 'box' 2
    Make 'tb-valign-back-to-top' 'box' @(2, 0)
    Make 'shape-valign-default' 'shape' $null
    Make 'shape-valign-bottom' 'shape' 2
    Make 'table-valign-default' 'table' $null
    Make 'table-valign-bottom' 'table' 2
} finally { $app.Quit() }
$report
