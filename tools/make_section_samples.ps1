# Page-number section samples (adding, changing and removing sections), Publisher 2021 via COM only.
# Usage: powershell -File make_section_samples.ps1 -OutDir samples\gen
param([Parameter(Mandatory = $true)][string]$OutDir)
$ErrorActionPreference = 'Stop'
if (Get-Process MSPUB -ErrorAction SilentlyContinue) { throw 'Publisher is already running; close it first.' }
$OutDir = (Resolve-Path $OutDir).Path
$template = Join-Path $PSScriptRoot '..\samples\blank.pub'
$app = New-Object -ComObject Publisher.Application
# A 4-page publication whose master page shows the page number.
function Base($path) {
    Copy-Item $template $path -Force
    $d = $app.Open($path)
    $b = $d.MasterPages(1).Shapes.AddTextbox(1, 72, 720, 144, 36)
    $null = $b.TextFrame.TextRange.InsertPageNumber()
    foreach ($i in 1..3) { $null = $d.Pages.Add(1, $d.Pages.Count) }
    $d
}
function Show($d, $name) {
    $o = "$name sections=$($d.Sections.Count)"
    foreach ($i in 1..$d.Sections.Count) {
        $s = $d.Sections($i)
        $o += " | s$i start=$($s.StartPageIndex) cont=$($s.ContinueNumbersFromPreviousSection) first=$($s.PageNumberStart) fmt=$($s.PageNumberFormat)"
    }
    $o += " | numbers=" + (($(foreach ($i in 1..$d.Pages.Count) { $d.Pages($i).PageNumber })) -join ',')
    $o
}
# Make a sample: run $steps on the base, save; when $later is given, reopen, run it, save again.
function Make($name, [scriptblock]$steps, [scriptblock]$later) {
    $path = Join-Path $OutDir "$name.pub"
    $d = Base $path
    if ($steps) { & $steps $d }
    $d.Save(); $d.Close()
    if ($later) { $d = $app.Open($path); & $later $d; $d.Save(); $d.Close() }
    $d = $app.Open($path); Show $d $name; $d.Close()
}
try {
    Make 'sect-none' $null
    Make 'sect-add3' { param($d) $null = $d.Sections.Add(3) }
    Make 'sect-add3-start1' { param($d) $s = $d.Sections.Add(3); $s.ContinueNumbersFromPreviousSection = $false; $s.PageNumberStart = 1 }
    Make 'sect-add3-roman' { param($d) $s = $d.Sections.Add(3); $s.PageNumberFormat = 2 }
    Make 'sect-start5' { param($d) $s = $d.Sections(1); $s.ContinueNumbersFromPreviousSection = $false; $s.PageNumberStart = 5 }
    Make 'sect-fmt-ordinal' { param($d) $d.Sections(1).PageNumberFormat = 5 }
    Make 'sect-fmt-cardtext' { param($d) $d.Sections(1).PageNumberFormat = 6 }
    Make 'sect-fmt-ordtext' { param($d) $d.Sections(1).PageNumberFormat = 7 }
    # Undoing changes after a save: back to defaults, and removing a section.
    Make 'sect-start5-reset' { param($d) $s = $d.Sections(1); $s.ContinueNumbersFromPreviousSection = $false; $s.PageNumberStart = 5 } `
        { param($d) $d.Sections(1).PageNumberStart = 1 }
    Make 'sect-roman-reset' { param($d) $d.Sections(1).PageNumberFormat = 2 } { param($d) $d.Sections(1).PageNumberFormat = 0 }
    Make 'sect-add3-deleted' { param($d) $null = $d.Sections.Add(3) } { param($d) $d.Sections(2).Delete() }
    Make 'sect-two-deleted-one' { param($d) $null = $d.Sections.Add(2); $s = $d.Sections.Add(4); $s.PageNumberFormat = 4 } { param($d) $d.Sections(2).Delete() }
} finally { $app.Quit() }
