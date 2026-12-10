# Opens our duplicate-page files (out/page-dup-full/*.pub, from the ignored test
# write_full_duplicate_samples_for_publisher) in Publisher 2021 through COM: lists every page's
# shapes, text and text-box links, saves a copy (a repair would show), then edits the text of the
# first text box on page 2 of the copy and checks page 1 did not change (spec 4ZD).
# Each file runs in its own job with a time limit, so a hang is reported, not waited for.
# Usage: powershell -File verify_duplicate_files.ps1 -Dir out\page-dup-full
param([Parameter(Mandatory = $true)][string]$Dir)
$ErrorActionPreference = 'Stop'
if (Get-Process MSPUB -ErrorAction SilentlyContinue) { throw 'Publisher is already running; close it first.' }
$Dir = (Resolve-Path $Dir).Path
$work = Join-Path $env:TEMP 'kp-dup-verify'
# A fresh folder: SaveAs over an existing file asks to replace it and waits.
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
New-Item -ItemType Directory -Force $work | Out-Null
$body = {
    param($file, $work)
    $ErrorActionPreference = 'Stop'
    function Line($s) {
        $o = "'$($s.Name)' type=$($s.Type) at=$([int]$s.Left),$([int]$s.Top)"
        if ($s.Type -eq 6) { $o += " group-items=$($s.GroupItems.Count)" }
        if ($s.HasTextFrame) {
            $t = ($s.TextFrame.TextRange.Text -replace '\r', '|')
            if ($t.Length -gt 40) { $t = $t.Substring(0, 40) + '...' }
            $o += " text='$t'"
            $n = $s.TextFrame.NextLinkedTextFrame; $p = $s.TextFrame.PreviousLinkedTextFrame
            if ($n) { $o += " next='$($n.Parent.Name)'" }
            if ($p) { $o += " prev='$($p.Parent.Name)'" }
        }
        if ($s.HasTable) {
            $t = $s.Table; $c = @()
            foreach ($r in 1..$t.Rows.Count) { foreach ($k in 1..$t.Columns.Count) { $c += $t.Rows($r).Cells($k).TextRange.Text.Trim() } }
            $o += " table=$($t.Rows.Count)x$($t.Columns.Count) cells=[$($c -join ',')]"
        }
        $o
    }
    function Snapshot($d, $only) {
        $res = @()
        foreach ($i in 1..$d.Pages.Count) {
            if ($only -and $i -ne $only) { continue }
            $shapes = $d.Pages($i).Shapes
            foreach ($k in 1..$shapes.Count) { $res += "p$i $(Line $shapes.Item($k))" }
        }
        $res
    }
    $app = New-Object -ComObject Publisher.Application
    try {
        $name = Split-Path $file -Leaf
        $d = $app.Open($file)
        "== ${name}: pages=$($d.Pages.Count)"
        foreach ($i in 1..$d.Pages.Count) {
            $shapes = $d.Pages($i).Shapes
            foreach ($k in 1..$shapes.Count) { "   p$i $(Line $shapes.Item($k))" }
        }
        $copy = Join-Path $work $name
        $d.SaveAs($copy); $d.Close()
        # The saved copy: edit the first text box of page 2; page 1 must not change.
        $d = $app.Open($copy)
        $before = (Snapshot $d 1) -join "`n"
        $shapes = $d.Pages(2).Shapes
        $target = $null
        foreach ($k in 1..$shapes.Count) {
            $s = $shapes.Item($k)
            if ($s.HasTextFrame -and -not $s.HasTable) { $target = $s; break }
        }
        if ($target) {
            $target.TextFrame.TextRange.Text = 'EDITED ON THE COPY'
            "   edit on page 2 left page 1 unchanged: $($before -eq ((Snapshot $d 1) -join "`n"))"
            # Save under another name so that Close() does not ask about the changes.
            $d.SaveAs((Join-Path $work ('edited-' + $name)))
        } else { "   (no text box on page 2 to edit)" }
        $d.Close()
    } finally { $app.Quit() }
}
foreach ($f in Get-ChildItem $Dir -Filter *.pub) {
    $job = Start-Job -ScriptBlock $body -ArgumentList $f.FullName, $work
    if (Wait-Job $job -Timeout 90) {
        try { Receive-Job $job } catch { "== $($f.Name): FAILED: $($_.Exception.Message)" }
    } else {
        "== $($f.Name): TIMEOUT (Publisher did not answer in 90 s)"
        Stop-Job $job; Get-Process MSPUB -ErrorAction SilentlyContinue | Stop-Process -Force
    }
}
