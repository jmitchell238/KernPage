# One publication-layout sample, Publisher 2021 via COM only: blank.pub with PageSetup.PageSize set to one entry of
# PageSetup.AvailablePageSizes (1-based catalogue index), saved. PublicationLayout is read-only in 2021, so the
# page-size catalogue is the only COM route to the booklet, fold, envelope, banner... layouts.
# Usage: powershell -File make_layout_samples.ps1 -OutDir samples\gen -Name layout-booklet-letter -Index 8
# (tools/make_layout_samples.sh runs the whole list, one process per sample, because some entries make Publisher hang.)
param([Parameter(Mandatory = $true)][string]$OutDir, [Parameter(Mandatory = $true)][string]$Name, [Parameter(Mandatory = $true)][int]$Index)
$ErrorActionPreference = 'Stop'
$OutDir = (Resolve-Path $OutDir).Path
$path = Join-Path $OutDir "$Name.pub"
Copy-Item (Join-Path $PSScriptRoot '..\samples\blank.pub') $path -Force
$app = New-Object -ComObject Publisher.Application
try {
    $d = $app.Open($path); $ps = $d.PageSetup
    $e = $ps.AvailablePageSizes.Item($Index)
    Write-Host "$Name entry '$($e.Name)' $($e.PageWidth)x$($e.PageHeight)"
    $ps.PageSize = $e
    Write-Host "set: layout=$($ps.PublicationLayout) mpps=$($ps.MultiplePagesPerSheet) W=$($ps.PageWidth) H=$($ps.PageHeight) pages=$($d.Pages.Count) top=$($ps.TopMargin) left=$($ps.LeftMargin) hgap=$($ps.HorizontalGap)"
    $d.Save(); $d.Close()
} finally { $app.Quit() }
