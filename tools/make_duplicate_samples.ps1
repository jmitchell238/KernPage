# Page.Duplicate samples for pages with a group, a table and linked text boxes (spec 4ZD),
# Publisher 2021 via COM only. For each case: <case>-src.pub (page 1 only, saved) and
# <case>-pub.pub (the same file after Pages(1).Duplicate(), saved), plus a read-back.
# Usage: powershell -File make_duplicate_samples.ps1 -OutDir samples\gen
param([Parameter(Mandatory = $true)][string]$OutDir)
$ErrorActionPreference = 'Stop'
if (Get-Process MSPUB -ErrorAction SilentlyContinue) { throw 'Publisher is already running; close it first.' }
$OutDir = (Resolve-Path $OutDir).Path
$template = Join-Path $PSScriptRoot '..\samples\blank.pub'
$app = New-Object -ComObject Publisher.Application
function Loose($d) {
    $b = $d.Pages(1).Shapes.AddTextbox(1, 72, 72, 144, 36)
    $b.TextFrame.TextRange.Text = 'Loose'
}
function Dump($d, $tag) {
    foreach ($i in 1..$d.Pages.Count) {
        foreach ($s in $d.Pages($i).Shapes) {
            $o = "$tag p$i '$($s.Name)' type=$($s.Type) at=$([int]$s.Left),$([int]$s.Top)"
            if ($s.Type -eq 6) { $o += " group-items=$($s.GroupItems.Count)" }
            if ($s.HasTextFrame) {
                $o += " text='$($s.TextFrame.TextRange.Text -replace '\r','|')'"
                $n = $s.TextFrame.NextLinkedTextFrame
                $pv = $s.TextFrame.PreviousLinkedTextFrame
                if ($n) { $o += " next='$($n.Parent.Name)'" }
                if ($pv) { $o += " prev='$($pv.Parent.Name)'" }
            }
            if ($s.HasTable) { $o += " table=$($s.Table.Rows.Count)x$($s.Table.Columns.Count)" }
            $o
        }
    }
}
function Make($name, [scriptblock]$build, [int]$page = 1) {
    $src = Join-Path $OutDir "$name-src.pub"
    $dst = Join-Path $OutDir "$name-pub.pub"
    Copy-Item $template $src -Force
    $d = $app.Open($src)
    & $build $d
    $d.Save(); $d.Close()
    Copy-Item $src $dst -Force
    $d = $app.Open($dst)
    $null = $d.Pages($page).Duplicate()
    $d.Save()
    Dump $d $name
    $d.Close()
}
try {
    Make 'dup-group' { param($d)
        Loose $d
        $a = $d.Pages(1).Shapes.AddTextbox(1, 72, 200, 144, 36); $a.TextFrame.TextRange.Text = 'GA'
        $r = $d.Pages(1).Shapes.AddShape(1, 250, 200, 80, 40)
        $g = $d.Pages(1).Shapes.Range(@($a.Name, $r.Name)).Group()
    }
    Make 'dup-table' { param($d)
        Loose $d
        $t = $d.Pages(1).Shapes.AddTable(2, 2, 72, 200, 288, 72)
        $t.Table.Rows(1).Cells(1).TextRange.Text = 'c11'
        $t.Table.Rows(1).Cells(2).TextRange.Text = 'c12'
        $t.Table.Rows(2).Cells(1).TextRange.Text = 'c21'
        $t.Table.Rows(2).Cells(2).TextRange.Text = 'c22'
    }
    Make 'dup-linked' { param($d)
        Loose $d
        $a = $d.Pages(1).Shapes.AddTextbox(1, 72, 200, 144, 36)
        $b = $d.Pages(1).Shapes.AddTextbox(1, 72, 300, 144, 36)
        $a.TextFrame.NextLinkedTextFrame = $b.TextFrame
        $a.TextFrame.TextRange.Text = ('word ' * 40)
    }
    Make 'dup-linked2' { param($d)
        $a = $d.Pages(1).Shapes.AddTextbox(1, 72, 72, 144, 36)
        $b = $d.Pages(1).Shapes.AddTextbox(1, 72, 150, 144, 36)
        $c = $d.Pages(1).Shapes.AddTextbox(1, 72, 230, 144, 36)
        $a.TextFrame.NextLinkedTextFrame = $b.TextFrame
        $b.TextFrame.NextLinkedTextFrame = $c.TextFrame
        $a.TextFrame.TextRange.Text = ('alpha beta gamma ' * 20)
        $o = $d.Pages(1).Shapes.AddTextbox(1, 72, 400, 144, 36); $o.TextFrame.TextRange.Text = 'After'
    }
    # A chain that runs over two pages; page 1 is duplicated (what happens to the link?).
    Make 'dup-linked-pages' { param($d)
        $null = $d.Pages.Add(1, 1)
        $a = $d.Pages(1).Shapes.AddTextbox(1, 72, 72, 144, 36)
        $b = $d.Pages(2).Shapes.AddTextbox(1, 72, 72, 144, 36)
        $a.TextFrame.NextLinkedTextFrame = $b.TextFrame
        $a.TextFrame.TextRange.Text = ('word ' * 40)
    }
    # The same chain, the page with its tail box duplicated.
    Make 'dup-linked-tail' { param($d)
        $null = $d.Pages.Add(1, 1)
        $a = $d.Pages(1).Shapes.AddTextbox(1, 72, 72, 144, 36)
        $b = $d.Pages(2).Shapes.AddTextbox(1, 72, 72, 144, 36)
        $a.TextFrame.NextLinkedTextFrame = $b.TextFrame
        $a.TextFrame.TextRange.Text = ('word ' * 40)
    } 2
    # Three boxes, two on page 1 and the third on page 2; page 1 duplicated.
    Make 'dup-linked-part' { param($d)
        $null = $d.Pages.Add(1, 1)
        $a = $d.Pages(1).Shapes.AddTextbox(1, 72, 72, 144, 36)
        $b = $d.Pages(1).Shapes.AddTextbox(1, 72, 150, 144, 36)
        $c = $d.Pages(2).Shapes.AddTextbox(1, 72, 72, 144, 36)
        $a.TextFrame.NextLinkedTextFrame = $b.TextFrame
        $b.TextFrame.NextLinkedTextFrame = $c.TextFrame
        $a.TextFrame.TextRange.Text = ('alpha beta gamma ' * 20)
    }
    # A chain with another box between its two boxes in the stacking order (story numbering).
    Make 'dup-linked-between' { param($d)
        $a = $d.Pages(1).Shapes.AddTextbox(1, 72, 72, 144, 36)
        $x = $d.Pages(1).Shapes.AddTextbox(1, 72, 150, 144, 36); $x.TextFrame.TextRange.Text = 'Between'
        $b = $d.Pages(1).Shapes.AddTextbox(1, 72, 230, 144, 36)
        $a.TextFrame.NextLinkedTextFrame = $b.TextFrame
        $a.TextFrame.TextRange.Text = ('alpha beta gamma ' * 20)
    }
    # A group that holds a text box and a table-free chain of two boxes is not tried; a group
    # inside a group is.
    Make 'dup-group-nested' { param($d)
        $a = $d.Pages(1).Shapes.AddTextbox(1, 72, 72, 144, 36); $a.TextFrame.TextRange.Text = 'N1'
        $r = $d.Pages(1).Shapes.AddShape(1, 250, 72, 60, 40)
        $g1 = $d.Pages(1).Shapes.Range(@($a.Name, $r.Name)).Group()
        $c = $d.Pages(1).Shapes.AddTextbox(1, 72, 200, 144, 36); $c.TextFrame.TextRange.Text = 'N2'
        $g2 = $d.Pages(1).Shapes.Range(@($g1.Name, $c.Name)).Group()
    }
    # A copy duplicated again: Publisher's own duplicate of page 2 of the file above (our writer
    # must give the same result for a chain that is itself a copy).
    foreach ($case in 'dup-linked2', 'dup-linked') {
        $from = Join-Path $OutDir "$case-pub.pub"
        $to = Join-Path $OutDir "$case-pub-twice.pub"
        Copy-Item $from $to -Force
        $d = $app.Open($to)
        $null = $d.Pages(2).Duplicate()
        $d.Save(); $d.Close()
    }
} finally { $app.Quit() }
