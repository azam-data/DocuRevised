# Real-Office check (P14-S1): opens what Ledger exports in Excel and Word,
# notes files that need repair, lets Excel recalculate and compares every
# formula cell with Ledger's value. Needs Excel and Word on this PC.
#
#   powershell -ExecutionPolicy Bypass -File office_check.ps1 -Ledger .\ledger.exe
#
# The report is printed and saved as office_check_report.txt in -Out.
param(
    [Parameter(Mandatory = $true)][string]$Ledger,
    [string]$Out = (Join-Path $env:TEMP 'ledger-office-check')
)
$ErrorActionPreference = 'Stop'
$Ledger = (Resolve-Path $Ledger).Path
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path

$p = Start-Process -FilePath $Ledger -ArgumentList '--office-corpus', "`"$Out`"" -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "Ledger could not write the files (exit code $($p.ExitCode))." }
$expected = Get-Content (Join-Path $Out 'expected.json') -Raw -Encoding UTF8 | ConvertFrom-Json

$report = New-Object System.Collections.Generic.List[string]
$failed = 0
function Say([string]$line) { $report.Add($line); Write-Host $line }
function Fail([string]$line) { $script:failed++; Say "FAIL  $line" }

# Excel's numbers for its own error values, as Value2 returns them.
$errors = @{ '#NULL!' = -2146826288; '#DIV/0!' = -2146826281; '#VALUE!' = -2146826273; '#REF!' = -2146826265
    '#NAME?' = -2146826259; '#NUM!' = -2146826252; '#N/A' = -2146826246 }

$excel = New-Object -ComObject Excel.Application
$word = New-Object -ComObject Word.Application
try {
    $excel.Visible = $false
    $excel.DisplayAlerts = $false
    $word.Visible = $false
    $word.DisplayAlerts = 0
    Say "Excel $($excel.Version), Word $($word.Version)"

    foreach ($file in $expected.files) {
        $xlsx = Join-Path $Out "$($file.name).xlsx"
        $book = $null
        try {
            # A file Excel would have to repair does not open while alerts are off.
            $book = $excel.Workbooks.Open($xlsx, 0, $true)
            $excel.CalculateFull()
            $wrong = 0
            foreach ($c in $file.cells) {
                $v = $book.Worksheets.Item($c.sheet).Cells.Item([int]$c.row, [int]$c.col).Value2
                $ok = switch ($c.kind) {
                    'number' { $v -is [double] -and [math]::Abs($v - [double]$c.value) -le [double]$c.tol }
                    'bool' { $v -is [bool] -and $v -eq [bool]$c.value }
                    'error' { ($v -is [int] -and $v -eq $errors[[string]$c.value]) -or ([string]$v -eq [string]$c.value) }
                    default { [string]$v -ceq [string]$c.value }
                }
                if (-not $ok) {
                    $wrong++
                    if ($wrong -le 10) { Say "      $($c.sheet) row $($c.row) col $($c.col): Ledger $($c.value), Excel $v" }
                }
            }
            if ($wrong) { Fail "$($file.name).xlsx: $wrong of $($file.cells.Count) formula cells differ" }
            else { Say "pass  $($file.name).xlsx: opens, $($file.cells.Count) formula cells agree" }
        } catch {
            Fail "$($file.name).xlsx: does not open cleanly ($($_.Exception.Message))"
        } finally {
            if ($book) { $book.Close($false) }
        }

        $docx = Join-Path $Out "$($file.name).docx"
        $doc = $null
        try {
            # Arguments 2-13: no conversion prompt, read only, ... , OpenAndRepair off.
            $m = [Type]::Missing
            $doc = $word.Documents.Open($docx, $false, $true, $false, $m, $m, $m, $m, $m, $m, $m, $m, $false)
            $notes = @()
            if ($doc.Comments.Count -lt [int]$file.comments) { $notes += "comments missing ($($doc.Comments.Count) of $($file.comments))" }
            if ($file.tracked -and $doc.Revisions.Count -eq 0) { $notes += 'tracked changes missing' }
            if ($notes) { Fail "$($file.name).docx: $($notes -join '; ')" }
            else { Say "pass  $($file.name).docx: opens, $($doc.ComputeStatistics(2)) pages, $($doc.Revisions.Count) revisions" }
        } catch {
            Fail "$($file.name).docx: does not open cleanly ($($_.Exception.Message))"
        } finally {
            if ($doc) { $doc.Close($false) }
        }
    }
} finally {
    $excel.Quit()
    $word.Quit()
    [void][Runtime.InteropServices.Marshal]::ReleaseComObject($excel)
    [void][Runtime.InteropServices.Marshal]::ReleaseComObject($word)
}

Say $(if ($failed) { "Result: $failed check(s) failed." } else { 'Result: all checks passed.' })
$report | Set-Content (Join-Path $Out 'office_check_report.txt') -Encoding UTF8
Write-Host "Report: $(Join-Path $Out 'office_check_report.txt')"
exit $failed
