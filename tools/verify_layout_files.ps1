# Opens .pub files in Publisher 2021 through COM and prints the sheet-layout properties of PageSetup.
# Usage: powershell -File verify_layout_files.ps1 -Files a.pub,b.pub
param([Parameter(Mandatory = $true)][string[]]$Files)
$ErrorActionPreference = 'Stop'
$app = New-Object -ComObject Publisher.Application
try {
    foreach ($f in ($Files -split ",")) {
        $d = $app.Open((Resolve-Path $f).Path); $ps = $d.PageSetup
        Write-Host ("{0}: W={1} H={2} pages={3} mpps={4} left={5} top={6} hgap={7} vgap={8}" -f (Split-Path $f -Leaf), $ps.PageWidth, $ps.PageHeight, $d.Pages.Count, $ps.MultiplePagesPerSheet, $ps.LeftMargin, $ps.TopMargin, $ps.HorizontalGap, $ps.VerticalGap)
        $d.Close()
    }
} finally { $app.Quit() }
