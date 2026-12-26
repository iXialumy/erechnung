<#
.SYNOPSIS
    Erstellt eine ZUGFeRD 2.3 (EN 16931) E-Rechnung als PDF/A-3b in reinem Windows PowerShell 5.1.

.EXAMPLE
    .\New-ERechnung.ps1 -Monat 2026-12 -Stunden 142,5

.EXAMPLE
    .\New-ERechnung.ps1 2026-12 142.5

.EXAMPLE
    .\New-ERechnung.ps1
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Monat,

    [Parameter(Position = 1)]
    [string]$Stunden,

    [string]$Rechnungsdatum,

    [switch]$Force,

    [string]$ConfigPath = (Join-Path $PSScriptRoot 'config.json'),

    [string]$StatePath = (Join-Path $PSScriptRoot 'state.json')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'src/ConfigState.ps1')
. (Join-Path $PSScriptRoot 'src/ZugferdXml.ps1')
. (Join-Path $PSScriptRoot 'src/PdfA3Writer.ps1')

$interactive = [string]::IsNullOrWhiteSpace($Monat) -and [string]::IsNullOrWhiteSpace($Stunden)

if ([string]::IsNullOrWhiteSpace($Monat)) {
    $defaultMonth = [DateTime]::Today.ToString('yyyy-MM', [System.Globalization.CultureInfo]::InvariantCulture)
    $enteredMonth = Read-Host "Leistungsmonat (YYYY-MM) [$defaultMonth]"
    $Monat = if ([string]::IsNullOrWhiteSpace($enteredMonth)) { $defaultMonth } else { $enteredMonth }
}

if ([string]::IsNullOrWhiteSpace($Stunden)) {
    $Stunden = Read-Host 'Geleistete Stunden'
}

$serviceMonth = ConvertFrom-ERechnungMonth -Raw $Monat
[decimal]$hours = ConvertFrom-ERechnungHours -Raw $Stunden

[DateTime]$issueDate = [DateTime]::Today
if (-not [string]::IsNullOrWhiteSpace($Rechnungsdatum)) {
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $parsedDate = [DateTime]::MinValue
    $ok = [DateTime]::TryParseExact($Rechnungsdatum.Trim(), 'yyyy-MM-dd', $inv, [System.Globalization.DateTimeStyles]::None, [ref]$parsedDate)
    if (-not $ok) {
        $ok = [DateTime]::TryParseExact($Rechnungsdatum.Trim(), 'dd.MM.yyyy', $inv, [System.Globalization.DateTimeStyles]::None, [ref]$parsedDate)
    }
    if (-not $ok) {
        throw "Ungültiges Rechnungsdatum '$Rechnungsdatum' (erwartet YYYY-MM-DD oder DD.MM.YYYY)."
    }
    $issueDate = $parsedDate
}

$config = Read-ERechnungConfig -Path $ConfigPath
$state  = Read-ERechnungState -Path $StatePath

$nextCounter = Get-NextInvoiceCounter -State $state -Year $issueDate.Year
$invoiceNumber = Format-InvoiceNumber -Prefix ([string]$config.invoice.prefix) -Year $issueDate.Year -Counter $nextCounter

$existingInvoice = Get-ExistingMonthInvoice -State $state -MonthKey $serviceMonth.MonthKey
if ($null -ne $existingInvoice -and -not $Force) {
    Write-Host ''
    Write-Host ("[ABBRUCH] Für den Leistungsmonat {0} wurde bereits" -f $serviceMonth.MonthKey) -ForegroundColor Yellow
    Write-Host ("          Rechnung {0} erstellt." -f $existingInvoice) -ForegroundColor Yellow
    Write-Host ("          Mit -Force eine neue Rechnung ({0}) anlegen." -f $invoiceNumber)
    exit 1
}

$model = New-ERechnungModel `
    -Config $config `
    -ServiceMonth $serviceMonth `
    -Hours $hours `
    -InvoiceNumber $invoiceNumber `
    -IssueDate $issueDate

$outDirRaw = [string]$config.invoice.outputDirectory
$outDir = if ([System.IO.Path]::IsPathRooted($outDirRaw)) {
    $outDirRaw
} else {
    $cfgDir = [System.IO.Path]::GetDirectoryName([System.IO.Path]::GetFullPath($ConfigPath))
    [System.IO.Path]::GetFullPath([System.IO.Path]::Combine($cfgDir, $outDirRaw))
}
$outputPath = [System.IO.Path]::Combine($outDir, $model.FileName)
$assetsDir = [System.IO.Path]::Combine($PSScriptRoot, 'assets')

$xmlBytes = New-ZugferdEn16931Xml -Model $model
Write-ZugferdPdfA3b -Model $model -FacturXXmlBytes $xmlBytes -AssetsDirectory $assetsDir -OutputPath $outputPath

# Zähler erst nach erfolgreichem Schreiben der PDF persistieren
Set-ERechnungStateEntry -State $state -Year $issueDate.Year -Counter $nextCounter -MonthKey $serviceMonth.MonthKey -InvoiceNumber $invoiceNumber
Save-ERechnungState -Path $StatePath -State $state

$de = [System.Globalization.CultureInfo]::GetCultureInfo('de-DE')
$fmtHours = $model.Hours.ToString('#,##0.00', $de)
$fmtRate  = $model.HourlyRate.ToString('#,##0.00', $de)
$fmtNet   = $model.NetAmount.ToString('#,##0.00', $de)
$fmtVat   = $model.VatAmount.ToString('#,##0.00', $de)
$fmtGross = $model.GrossAmount.ToString('#,##0.00', $de)
$fmtVatPct = Format-CiiDecimal -Value $model.VatRate -Decimals -1

Write-Host ''
if ($interactive) {
    Write-Host ("Rechnungsnr.   : {0}" -f $model.InvoiceNumber)
    Write-Host ("Gesamt (brutto): {0} EUR ({1} EUR netto + {2} EUR USt)" -f $fmtGross, $fmtNet, $fmtVat)
} else {
    Write-Host ("Leistungsmonat : {0} {1} ({2} - {3})" -f $serviceMonth.MonthName, $serviceMonth.Year, (Format-DeDate $serviceMonth.StartDate), (Format-DeDate $serviceMonth.EndDate))
    Write-Host ("Rechnungsnr.   : {0}" -f $model.InvoiceNumber)
    Write-Host ("Rechnungsdatum : {0}  (Fällig: {1})" -f (Format-DeDate $model.IssueDate), (Format-DeDate $model.DueDate))
    Write-Host ("Position       : {0} h x {1} EUR = {2} EUR netto" -f $fmtHours, $fmtRate, $fmtNet)
    Write-Host ("USt ({0} %)     : {1} EUR" -f $fmtVatPct, $fmtVat)
    Write-Host ("Gesamt (brutto): {0} EUR" -f $fmtGross)
}
Write-Host ''
Write-Host '[OK] ZUGFeRD 2.3 (EN 16931) PDF/A-3b erstellt:' -ForegroundColor Green
Write-Host ("     {0}" -f $outputPath)
