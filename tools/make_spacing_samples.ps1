# Character spacing samples, Publisher 2021 via COM only. Usage: powershell -File make_spacing_samples.ps1 -OutDir samples\gen
param([Parameter(Mandatory = $true)][string]$OutDir)
$ErrorActionPreference = 'Stop'
if (Get-Process MSPUB -ErrorAction SilentlyContinue) { throw 'Publisher is already running; close it first.' }
$OutDir = (Resolve-Path $OutDir).Path
$template = Join-Path $PSScriptRoot '..\samples\blank.pub'
# Tracking presets (PbTrackingPresetType): 0 very loose 125%, 1 loose 112.5%, 2 normal, 3 tight 87.5%, 4 very tight 75%; -1 custom.
# AutomaticPairKerningThreshold = 0 is refused by COM, so there is no "kerning off" sample.
$app = New-Object -ComObject Publisher.Application
function Make($name, [scriptblock]$set, [switch]$Part) {
    $path = Join-Path $OutDir "$name.pub"
    Copy-Item $template $path -Force
    $d = $app.Open($path)
    $s = $d.Pages(1).Shapes.AddTextbox(1, 72, 72, 288, 144); $s.TextFrame.TextRange.Text = 'Character spacing sample text'
    $r = $s.TextFrame.TextRange
    if ($Part) { $r = $r.Characters(11, 7) }   # "spacing"
    if ($set) { & $set $r.Font }
    $d.Save(); $d.Close()
    $d = $app.Open($path); $t = $d.Pages(1).Shapes(1).TextFrame.TextRange
    $out = "$name"
    foreach ($i in 1, 11) {
        $f = $t.Characters($i, 1).Font
        $out += " | ch$i track=$($f.Tracking) preset=$($f.TrackingPreset) scale=$($f.Scaling) kern=$($f.Kerning) auto=$($f.AutomaticPairKerningThreshold)"
    }
    $out
    $d.Close()
}
try {
    Make 'spacing-none' $null
    Make 'spacing-very-tight' { param($f) $f.TrackingPreset = 4 }
    Make 'spacing-tight' { param($f) $f.TrackingPreset = 3 }
    Make 'spacing-loose' { param($f) $f.TrackingPreset = 1 }
    Make 'spacing-very-loose' { param($f) $f.TrackingPreset = 0 }
    Make 'spacing-track-130' { param($f) $f.Tracking = 130 }
    Make 'spacing-track-80' { param($f) $f.Tracking = 80 }
    Make 'spacing-scale-150' { param($f) $f.Scaling = 150 }
    Make 'spacing-scale-50' { param($f) $f.Scaling = 50 }
    Make 'spacing-kern-plus2' { param($f) $f.Kerning = 2 }
    Make 'spacing-kern-minus1' { param($f) $f.Kerning = -1 }
    Make 'spacing-autokern-8' { param($f) $f.AutomaticPairKerningThreshold = 8 }
    Make 'spacing-part-track-150' { param($f) $f.Tracking = 150 } -Part
    Make 'spacing-all' { param($f) $f.Tracking = 120; $f.Scaling = 90; $f.Kerning = 1.5 }
} finally { $app.Quit() }
