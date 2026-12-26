<#
.SYNOPSIS
    Selbstständiger Test-Suite-Runner (Windows PowerShell 5.1 & PowerShell 7+ kompatibel).
#>
param(
    [string]$OutputDir
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
. (Join-Path $repoRoot 'src/ConfigState.ps1')
. (Join-Path $repoRoot 'src/ZugferdXml.ps1')
. (Join-Path $repoRoot 'src/PdfA3Writer.ps1')

function Assert-Equal {
    param($Expected, $Actual, [string]$Message)
    if ($Expected -ne $Actual) {
        throw "ASSERT FAILED ($Message): expected '$Expected', got '$Actual'"
    }
}

function Assert-Throws {
    param([scriptblock]$Action, [string]$Message)
    $threw = $false
    try {
        & $Action
    } catch {
        $threw = $true
    }
    if (-not $threw) {
        throw "ASSERT FAILED ($Message): expected exception, but none was thrown"
    }
}

Write-Host '=== 1. Eingabe-Parsing (Monat & Stunden) ==='
Assert-Equal ([decimal]142.5)  (ConvertFrom-ERechnungHours '142,5')  'Comma decimal hours'
Assert-Equal ([decimal]142.5)  (ConvertFrom-ERechnungHours '142.5')  'Dot decimal hours'
Assert-Equal ([decimal]160)    (ConvertFrom-ERechnungHours '160')    'Integer hours'
Assert-Throws { ConvertFrom-ERechnungHours '0' }       'Zero hours rejected'
Assert-Throws { ConvertFrom-ERechnungHours '-5' }      'Negative hours rejected'
Assert-Throws { ConvertFrom-ERechnungHours '142.5,0' } 'Mixed separator rejected'

$mDec = ConvertFrom-ERechnungMonth '2026-12'
Assert-Equal 'Dezember' $mDec.MonthName 'German month name'
Assert-Equal '20261201' (Format-CiiDate102 $mDec.StartDate) 'Month start'
Assert-Equal '20261231' (Format-CiiDate102 $mDec.EndDate)   'Month end'
$mFebLeap = ConvertFrom-ERechnungMonth '2028-02'
Assert-Equal '20280229' (Format-CiiDate102 $mFebLeap.EndDate) 'Leap year February'
Assert-Throws { ConvertFrom-ERechnungMonth '2026-13' } 'Invalid month 13'

Write-Host '=== 2. Kaufmännische Rundung (AwayFromZero statt Banker Rounding) ==='
$cfg = Read-ERechnungConfig -Path (Join-Path $repoRoot 'config.example.json')
$issue = [DateTime]::new(2026, 12, 26)

# 142.5 h x 109.00 = 15532.50 netto, 19% = 2951.175 -> 2951.18, brutto = 18483.68
$m1 = New-ERechnungModel -Config $cfg -ServiceMonth $mDec -Hours ([decimal]142.5) -InvoiceNumber 'RE-2026-001' -IssueDate $issue
Assert-Equal ([decimal]15532.50) $m1.NetAmount   '142.5h net'
Assert-Equal ([decimal]2951.18)  $m1.VatAmount   '142.5h vat'
Assert-Equal ([decimal]18483.68) $m1.GrossAmount '142.5h gross'
Assert-Equal '20270125' (Format-CiiDate102 $m1.DueDate) '30 days due date'

# Kritischer Banker's-Rounding-Testfall: 143.5 h x 109.00 = 15641.50 netto, 19% = 2971.885 -> 2971.89 (NICHT 2971.88!)
$m2 = New-ERechnungModel -Config $cfg -ServiceMonth $mDec -Hours ([decimal]143.5) -InvoiceNumber 'RE-2026-002' -IssueDate $issue
Assert-Equal ([decimal]15641.50) $m2.NetAmount   '143.5h net'
Assert-Equal ([decimal]2971.89)  $m2.VatAmount   '143.5h vat AwayFromZero'
Assert-Equal ([decimal]18613.39) $m2.GrossAmount '143.5h gross'

# 142.25 h x 109.00 = 15505.25 netto, 19% = 2945.9975 -> 2946.00, brutto = 18451.25
$m3 = New-ERechnungModel -Config $cfg -ServiceMonth $mDec -Hours ([decimal]142.25) -InvoiceNumber 'RE-2026-003' -IssueDate $issue
Assert-Equal ([decimal]15505.25) $m3.NetAmount   '142.25h net'
Assert-Equal ([decimal]2946.00)  $m3.VatAmount   '142.25h vat'
Assert-Equal ([decimal]18451.25) $m3.GrossAmount '142.25h gross'

Write-Host '=== 3. State-Nummernkreis (Jahres-Reset & Doppel-Monats-Schutz) ==='
$workDir = if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    Join-Path ([System.IO.Path]::GetTempPath()) ("erechnung-test-" + [Guid]::NewGuid().ToString('N'))
} else {
    [System.IO.Path]::GetFullPath($OutputDir)
}
if (-not [System.IO.Directory]::Exists($workDir)) {
    [void][System.IO.Directory]::CreateDirectory($workDir)
}

$tmpCfgPath = Join-Path $workDir 'config.test.json'
$tmpStatePath = Join-Path $workDir 'state.test.json'
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
$cfg.invoice.outputDirectory = $workDir
[System.IO.File]::WriteAllText($tmpCfgPath, ($cfg | ConvertTo-Json -Depth 5), $utf8NoBom)

$cliScript = Join-Path $repoRoot 'New-ERechnung.ps1'

# Erster Lauf: 2026-12 mit 142,5 h -> RE-2026-001
& $cliScript -Monat '2026-12' -Stunden '142,5' -Rechnungsdatum '2026-12-26' -ConfigPath $tmpCfgPath -StatePath $tmpStatePath
$pdf1 = Join-Path $workDir 'RE-2026-001_2026-12.pdf'
if (-not [System.IO.File]::Exists($pdf1)) { throw "PDF 1 nicht erzeugt: $pdf1" }

# Zweiter Lauf für selben Monat ohne -Force muss abbrechen (Exit 1), ohne Zähler hochzuzählen
$psExe = if ($PSVersionTable.PSEdition -eq 'Core') { (Get-Process -Id $PID).Path } else { 'powershell.exe' }
& $psExe -NoProfile -NonInteractive -File $cliScript -Monat '2026-12' -Stunden '142,5' -Rechnungsdatum '2026-12-26' -ConfigPath $tmpCfgPath -StatePath $tmpStatePath
Assert-Equal 1 $LASTEXITCODE 'Duplicate month blocked without -Force'
$global:LASTEXITCODE = 0

# Dritter Lauf: 2026-11 mit 143.5 h (AwayFromZero-Testfall) -> RE-2026-002
& $cliScript -Monat '2026-11' -Stunden '143.5' -Rechnungsdatum '2026-12-26' -ConfigPath $tmpCfgPath -StatePath $tmpStatePath
$pdf2 = Join-Path $workDir 'RE-2026-002_2026-11.pdf'
if (-not [System.IO.File]::Exists($pdf2)) { throw "PDF 2 nicht erzeugt: $pdf2" }

# Vierter Lauf: Jahreswechsel 2027 -> RE-2027-001
& $cliScript -Monat '2027-01' -Stunden '100' -Rechnungsdatum '2027-01-31' -ConfigPath $tmpCfgPath -StatePath $tmpStatePath
$pdf3 = Join-Path $workDir 'RE-2027-001_2027-01.pdf'
if (-not [System.IO.File]::Exists($pdf3)) { throw "PDF 3 (Jahres-Reset) nicht erzeugt: $pdf3" }

Write-Host '=== 4. PDF/A-3b & Factur-X Struktur-Checks ==='
foreach ($p in @($pdf1, $pdf2, $pdf3)) {
    $raw = [System.IO.File]::ReadAllBytes($p)
    $txt = [System.Text.Encoding]::ASCII.GetString($raw)
    if (-not $txt.StartsWith('%PDF-1.7'))            { throw "${p}: fehlender PDF-1.7-Header" }
    if ($txt.IndexOf('/AFRelationship /Alternative') -lt 0) { throw "${p}: fehlendes /AFRelationship /Alternative" }
    if ($txt.IndexOf('(factur-x.xml)') -lt 0)        { throw "${p}: fehlende factur-x.xml Verknüpfung" }
    if ($txt.IndexOf('<fx:ConformanceLevel>EN 16931</fx:ConformanceLevel>') -lt 0) { throw "${p}: fehlendes XMP ConformanceLevel" }
    if ($txt.IndexOf('%%EOF') -lt 0)                 { throw "${p}: fehlendes %%EOF" }
    Write-Host ("  [OK] {0} ({1} Bytes)" -f [System.IO.Path]::GetFileName($p), $raw.Length)
}

Write-Host '=== ALLE TESTS ERFOLGREICH ===' -ForegroundColor Green
