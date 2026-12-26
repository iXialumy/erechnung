Set-StrictMode -Version Latest

$script:GermanMonths = @(
    '', 'Januar', 'Februar', 'März', 'April', 'Mai', 'Juni',
    'Juli', 'August', 'September', 'Oktober', 'November', 'Dezember'
)

function Get-GermanMonthName {
    param([Parameter(Mandatory = $true)][int]$Month)
    if ($Month -lt 1 -or $Month -gt 12) {
        throw "Ungültiger Monat: $Month (erwartet 1..12)."
    }
    return $script:GermanMonths[$Month]
}

function ConvertFrom-ERechnungHours {
    param([Parameter(Mandatory = $true)][string]$Raw)

    $trimmed = $Raw.Trim()
    if ([string]::IsNullOrWhiteSpace($trimmed)) {
        throw 'Geleistete Stunden dürfen nicht leer sein.'
    }

    # Erlaubt Komma oder Punkt als Dezimaltrennzeichen, aber nicht beides gemischt
    if ($trimmed.Contains(',') -and $trimmed.Contains('.')) {
        throw "Ungültiges Stundenformat '$Raw' (bitte entweder Komma oder Punkt verwenden, z. B. 142,5)."
    }
    $normalized = $trimmed.Replace(',', '.')

    [decimal]$parsed = 0
    $style = [System.Globalization.NumberStyles]::AllowDecimalPoint
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    if (-not [decimal]::TryParse($normalized, $style, $inv, [ref]$parsed) -or $parsed -le 0) {
        throw "Ungültige Stundenzahl '$Raw' (erwartet positive Dezimalzahl, z. B. 142,5)."
    }

    return $parsed
}

function ConvertFrom-ERechnungMonth {
    param([Parameter(Mandatory = $true)][string]$Raw)

    $trimmed = $Raw.Trim()
    if ($trimmed -notmatch '^(\d{4})-(0[1-9]|1[0-2])$') {
        throw "Ungültiger Leistungsmonat '$Raw' (erwartet YYYY-MM, z. B. 2026-12)."
    }

    $year = [int]$Matches[1]
    $month = [int]$Matches[2]
    $daysInMonth = [DateTime]::DaysInMonth($year, $month)
    $startDate = [DateTime]::new($year, $month, 1)
    $endDate = [DateTime]::new($year, $month, $daysInMonth)

    return [PSCustomObject]@{
        Year      = $year
        Month     = $month
        MonthKey  = $trimmed
        MonthName = Get-GermanMonthName -Month $month
        StartDate = $startDate
        EndDate   = $endDate
    }
}

function Assert-RequiredString {
    param(
        [object]$Value,
        [string]$FieldName
    )
    if ($null -eq $Value -or [string]::IsNullOrWhiteSpace([string]$Value)) {
        throw "Pflichtfeld '$FieldName' fehlt oder ist leer in der Konfiguration."
    }
}

function Read-ERechnungConfig {
    param([Parameter(Mandatory = $true)][string]$Path)

    if (-not [System.IO.File]::Exists($Path)) {
        throw "Konfigurationsdatei nicht gefunden: $Path (kopiere config.example.json nach config.json und trage deine Stammdaten ein)."
    }

    $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
    $json = [System.IO.File]::ReadAllText($Path, $utf8NoBom)
    $cfg = $json | ConvertFrom-Json

    if ($null -eq $cfg.seller)  { throw "Abschnitt 'seller' fehlt in $Path." }
    if ($null -eq $cfg.buyer)   { throw "Abschnitt 'buyer' fehlt in $Path." }
    if ($null -eq $cfg.bank)    { throw "Abschnitt 'bank' fehlt in $Path." }
    if ($null -eq $cfg.invoice) { throw "Abschnitt 'invoice' fehlt in $Path." }

    Assert-RequiredString $cfg.seller.name        'seller.name'
    Assert-RequiredString $cfg.seller.street      'seller.street'
    Assert-RequiredString $cfg.seller.postalCode  'seller.postalCode'
    Assert-RequiredString $cfg.seller.city        'seller.city'
    Assert-RequiredString $cfg.seller.countryCode 'seller.countryCode'
    Assert-RequiredString $cfg.seller.vatId       'seller.vatId'

    $vatId = ([string]$cfg.seller.vatId).Trim().Replace(' ', '').ToUpperInvariant()
    if ($vatId -notmatch '^DE[0-9]{9}$') {
        throw "Ungültige deutsche USt-IdNr. '$($cfg.seller.vatId)' in seller.vatId (erwartet Format DE123456789)."
    }
    $cfg.seller.vatId = $vatId

    $sellerCountry = ([string]$cfg.seller.countryCode).Trim().ToUpperInvariant()
    if ($sellerCountry -notmatch '^[A-Z]{2}$') {
        throw "Ungültiger Ländercode '$($cfg.seller.countryCode)' in seller.countryCode (ISO 3166-1 Alpha-2, z. B. DE)."
    }
    $cfg.seller.countryCode = $sellerCountry

    Assert-RequiredString $cfg.buyer.name        'buyer.name'
    Assert-RequiredString $cfg.buyer.street      'buyer.street'
    Assert-RequiredString $cfg.buyer.postalCode  'buyer.postalCode'
    Assert-RequiredString $cfg.buyer.city        'buyer.city'
    Assert-RequiredString $cfg.buyer.countryCode 'buyer.countryCode'

    $buyerCountry = ([string]$cfg.buyer.countryCode).Trim().ToUpperInvariant()
    if ($buyerCountry -notmatch '^[A-Z]{2}$') {
        throw "Ungültiger Ländercode '$($cfg.buyer.countryCode)' in buyer.countryCode (ISO 3166-1 Alpha-2, z. B. DE)."
    }
    $cfg.buyer.countryCode = $buyerCountry

    Assert-RequiredString $cfg.bank.iban 'bank.iban'
    $iban = ([string]$cfg.bank.iban).Trim().Replace(' ', '').ToUpperInvariant()
    if ($iban -notmatch '^[A-Z]{2}[0-9]{2}[A-Z0-9]{11,30}$') {
        throw "Ungültige IBAN '$($cfg.bank.iban)' in bank.iban."
    }
    $cfg.bank.iban = $iban

    [decimal]$hourlyRate = [decimal]$cfg.invoice.hourlyRate
    if ($hourlyRate -le 0) {
        throw "Ungültiger Stundensatz '$($cfg.invoice.hourlyRate)' in invoice.hourlyRate."
    }

    [decimal]$vatRate = [decimal]$cfg.invoice.vatRate
    if ($vatRate -lt 0 -or $vatRate -gt 100) {
        throw "Ungültiger USt-Satz '$($cfg.invoice.vatRate)' in invoice.vatRate."
    }

    [int]$paymentTermDays = [int]$cfg.invoice.paymentTermDays
    if ($paymentTermDays -lt 0) {
        throw "Ungültiges Zahlungsziel '$($cfg.invoice.paymentTermDays)' in invoice.paymentTermDays."
    }

    Assert-RequiredString $cfg.invoice.prefix           'invoice.prefix'
    Assert-RequiredString $cfg.invoice.lineItemTemplate 'invoice.lineItemTemplate'
    Assert-RequiredString $cfg.invoice.outputDirectory  'invoice.outputDirectory'

    return $cfg
}

function Read-ERechnungState {
    param([Parameter(Mandatory = $true)][string]$Path)

    if (-not [System.IO.File]::Exists($Path)) {
        return [PSCustomObject]@{
            years  = [PSCustomObject]@{}
            months = [PSCustomObject]@{}
        }
    }

    $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
    $json = [System.IO.File]::ReadAllText($Path, $utf8NoBom)
    if ([string]::IsNullOrWhiteSpace($json)) {
        return [PSCustomObject]@{
            years  = [PSCustomObject]@{}
            months = [PSCustomObject]@{}
        }
    }

    $state = $json | ConvertFrom-Json
    if ($null -eq $state.years)  { $state | Add-Member -NotePropertyName 'years'  -NotePropertyValue ([PSCustomObject]@{}) -Force }
    if ($null -eq $state.months) { $state | Add-Member -NotePropertyName 'months' -NotePropertyValue ([PSCustomObject]@{}) -Force }
    return $state
}

function Save-ERechnungState {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][PSCustomObject]$State
    )

    $dir = [System.IO.Path]::GetDirectoryName($Path)
    if (-not [string]::IsNullOrEmpty($dir) -and -not [System.IO.Directory]::Exists($dir)) {
        [void][System.IO.Directory]::CreateDirectory($dir)
    }

    $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
    $json = $State | ConvertTo-Json -Depth 5
    [System.IO.File]::WriteAllText($Path, $json + "`n", $utf8NoBom)
}

function Get-ExistingMonthInvoice {
    param(
        [Parameter(Mandatory = $true)][PSCustomObject]$State,
        [Parameter(Mandatory = $true)][string]$MonthKey
    )

    $prop = $State.months.PSObject.Properties[$MonthKey]
    if ($null -ne $prop -and -not [string]::IsNullOrWhiteSpace([string]$prop.Value)) {
        return [string]$prop.Value
    }
    return $null
}

function Get-NextInvoiceCounter {
    param(
        [Parameter(Mandatory = $true)][PSCustomObject]$State,
        [Parameter(Mandatory = $true)][int]$Year
    )

    $yearKey = $Year.ToString([System.Globalization.CultureInfo]::InvariantCulture)
    $prop = $State.years.PSObject.Properties[$yearKey]
    if ($null -eq $prop) {
        return 1
    }
    return ([int]$prop.Value) + 1
}

function Format-InvoiceNumber {
    param(
        [Parameter(Mandatory = $true)][string]$Prefix,
        [Parameter(Mandatory = $true)][int]$Year,
        [Parameter(Mandatory = $true)][int]$Counter
    )

    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    return ('{0}-{1:D4}-{2:D3}' -f $Prefix.Trim(), $Year, $Counter).ToString($inv)
}

function Set-ERechnungStateEntry {
    param(
        [Parameter(Mandatory = $true)][PSCustomObject]$State,
        [Parameter(Mandatory = $true)][int]$Year,
        [Parameter(Mandatory = $true)][int]$Counter,
        [Parameter(Mandatory = $true)][string]$MonthKey,
        [Parameter(Mandatory = $true)][string]$InvoiceNumber
    )

    $yearKey = $Year.ToString([System.Globalization.CultureInfo]::InvariantCulture)
    $State.years  | Add-Member -NotePropertyName $yearKey  -NotePropertyValue $Counter       -Force
    $State.months | Add-Member -NotePropertyName $MonthKey -NotePropertyValue $InvoiceNumber -Force
}

function New-ERechnungModel {
    param(
        [Parameter(Mandatory = $true)][PSCustomObject]$Config,
        [Parameter(Mandatory = $true)][PSCustomObject]$ServiceMonth,
        [Parameter(Mandatory = $true)][decimal]$Hours,
        [Parameter(Mandatory = $true)][string]$InvoiceNumber,
        [Parameter(Mandatory = $true)][DateTime]$IssueDate
    )

    [decimal]$hourlyRate = [decimal]$Config.invoice.hourlyRate
    [decimal]$vatRate = [decimal]$Config.invoice.vatRate
    [int]$termDays = [int]$Config.invoice.paymentTermDays

    # Kaufmännisches Runden (Half Away From Zero) — kein Banker's Rounding!
    [decimal]$netAmount = [Math]::Round($Hours * $hourlyRate, 2, [System.MidpointRounding]::AwayFromZero)
    [decimal]$vatAmount = [Math]::Round($netAmount * $vatRate / 100, 2, [System.MidpointRounding]::AwayFromZero)
    [decimal]$grossAmount = $netAmount + $vatAmount
    [DateTime]$dueDate = $IssueDate.AddDays($termDays)

    $lineDesc = ([string]$Config.invoice.lineItemTemplate).
        Replace('{Monat}', $ServiceMonth.MonthName).
        Replace('{Jahr}', $ServiceMonth.Year.ToString([System.Globalization.CultureInfo]::InvariantCulture))

    $paymentTermText = if ($Config.invoice.PSObject.Properties['paymentTermText'] -and -not [string]::IsNullOrWhiteSpace([string]$Config.invoice.paymentTermText)) {
        [string]$Config.invoice.paymentTermText
    } else {
        "Zahlbar innerhalb von $termDays Tagen ohne Abzug."
    }

    $fileName = "{0}_{1}.pdf" -f $InvoiceNumber, $ServiceMonth.MonthKey

    return [PSCustomObject]@{
        InvoiceNumber       = $InvoiceNumber
        IssueDate           = $IssueDate
        DueDate             = $dueDate
        PaymentTermDays     = $termDays
        PaymentTermText     = $paymentTermText
        ServiceMonth        = $ServiceMonth
        Hours               = $Hours
        HourlyRate          = $hourlyRate
        VatRate             = $vatRate
        NetAmount           = $netAmount
        VatAmount           = $vatAmount
        GrossAmount         = $grossAmount
        LineItemDescription = $lineDesc
        FileName            = $fileName
        Seller              = $Config.seller
        Buyer               = $Config.buyer
        Bank                = $Config.bank
    }
}
