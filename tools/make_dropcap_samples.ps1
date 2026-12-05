# Drop cap samples, Publisher 2021 via COM only. Usage: powershell -File make_dropcap_samples.ps1 -OutDir samples\gen
param([Parameter(Mandatory = $true)][string]$OutDir)
$ErrorActionPreference = 'Stop'
if (Get-Process MSPUB -ErrorAction SilentlyContinue) { throw 'Publisher is already running; close it first.' }
$OutDir = (Resolve-Path $OutDir).Path
$template = Join-Path $PSScriptRoot '..\samples\blank.pub'
$words = ('Drop cap sample paragraph with enough words to wrap over several lines. ' * 4).Trim()
$app = New-Object -ComObject Publisher.Application
function Make($name, [scriptblock]$set) {
    $path = Join-Path $OutDir "$name.pub"
    Copy-Item $template $path -Force
    $d = $app.Open($path)
    $s = $d.Pages(1).Shapes.AddTextbox(1, 72, 72, 288, 144); $s.TextFrame.TextRange.Text = $words
    if ($set) { & $set $s.TextFrame.TextRange.Paragraphs(1).DropCap }
    $d.Save(); $d.Close()
    $d = $app.Open($path); $c = $d.Pages(1).Shapes(1).TextFrame.TextRange.Paragraphs(1).DropCap
    "$name size=$($c.Size) span=$($c.Span) linesUp=$($c.LinesUp) font=$($c.FontName) bold=$($c.FontBold) italic=$($c.FontItalic) color=$($c.FontColor.RGB)"
    $d.Close()
}
try {
    Make 'dropcap-none' $null
    Make 'dropcap-3lines' { param($c) $c.Size = 3 }
    Make 'dropcap-5lines' { param($c) $c.Size = 5 }
    Make 'dropcap-span3' { param($c) $c.Size = 3; $c.Span = 3 }
    Make 'dropcap-raised' { param($c) $c.Size = 3; $c.LinesUp = 2 }
    Make 'dropcap-font' { param($c) $c.Size = 3; $c.FontName = 'Georgia'; $c.FontBold = $true; $c.FontItalic = $true }
    Make 'dropcap-color' { param($c) $c.Size = 3; $c.FontColor.RGB = 0x0000C0 }
    Make 'dropcap-cleared' { param($c) $c.Size = 3; $c.Clear() }
} finally { $app.Quit() }
