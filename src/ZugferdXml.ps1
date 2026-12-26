Set-StrictMode -Version Latest

function Format-CiiDecimal {
    param(
        [Parameter(Mandatory = $true)][decimal]$Value,
        [int]$Decimals = 2
    )
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    if ($Decimals -lt 0) {
        # Für Mengen (BT-129): ohne unnötige Nullen am Ende, aber mind. Ganzzahl
        return $Value.ToString('0.####', $inv)
    }
    $fmt = '0.' + ('0' * $Decimals)
    return $Value.ToString($fmt, $inv)
}

function Format-CiiDate102 {
    param([Parameter(Mandatory = $true)][DateTime]$Date)
    return $Date.ToString('yyyyMMdd', [System.Globalization.CultureInfo]::InvariantCulture)
}

function New-ZugferdEn16931Xml {
    param([Parameter(Mandatory = $true)][PSCustomObject]$Model)

    $nsRsm = 'urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100'
    $nsQdt = 'urn:un:unece:uncefact:data:standard:QualifiedDataType:100'
    $nsRam = 'urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100'
    $nsUdt = 'urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100'

    $ms = [System.IO.MemoryStream]::new()
    $settings = [System.Xml.XmlWriterSettings]::new()
    $settings.Encoding = [System.Text.UTF8Encoding]::new($false)
    $settings.Indent = $true
    $settings.IndentChars = '  '
    $settings.NewLineChars = "`n"

    $w = [System.Xml.XmlWriter]::Create($ms, $settings)
    try {
        $w.WriteStartDocument()
        $w.WriteStartElement('rsm', 'CrossIndustryInvoice', $nsRsm)
        $w.WriteAttributeString('xmlns', 'qdt', $null, $nsQdt)
        $w.WriteAttributeString('xmlns', 'ram', $null, $nsRam)
        $w.WriteAttributeString('xmlns', 'udt', $null, $nsUdt)

        # 1. ExchangedDocumentContext (BT-24)
        $w.WriteStartElement('rsm', 'ExchangedDocumentContext', $nsRsm)
        $w.WriteStartElement('ram', 'GuidelineSpecifiedDocumentContextParameter', $nsRam)
        $w.WriteElementString('ram', 'ID', $nsRam, 'urn:cen.eu:en16931:2017')
        $w.WriteEndElement()
        $w.WriteEndElement()

        # 2. ExchangedDocument (BT-1, BT-3, BT-2)
        $w.WriteStartElement('rsm', 'ExchangedDocument', $nsRsm)
        $w.WriteElementString('ram', 'ID', $nsRam, [string]$Model.InvoiceNumber)
        $w.WriteElementString('ram', 'TypeCode', $nsRam, '380')
        $w.WriteStartElement('ram', 'IssueDateTime', $nsRam)
        $w.WriteStartElement('udt', 'DateTimeString', $nsUdt)
        $w.WriteAttributeString('format', '102')
        $w.WriteString((Format-CiiDate102 -Date $Model.IssueDate))
        $w.WriteEndElement()
        $w.WriteEndElement()
        $w.WriteEndElement()

        # 3. SupplyChainTradeTransaction
        $w.WriteStartElement('rsm', 'SupplyChainTradeTransaction', $nsRsm)

        # 3.1 IncludedSupplyChainTradeLineItem (strikte XSD-Reihenfolge: VOR ApplicableHeaderTradeAgreement)
        $w.WriteStartElement('ram', 'IncludedSupplyChainTradeLineItem', $nsRam)

        $w.WriteStartElement('ram', 'AssociatedDocumentLineDocument', $nsRam)
        $w.WriteElementString('ram', 'LineID', $nsRam, '1')
        $w.WriteEndElement()

        $w.WriteStartElement('ram', 'SpecifiedTradeProduct', $nsRam)
        $w.WriteElementString('ram', 'Name', $nsRam, [string]$Model.LineItemDescription)
        $w.WriteEndElement()

        $w.WriteStartElement('ram', 'SpecifiedLineTradeAgreement', $nsRam)
        $w.WriteStartElement('ram', 'NetPriceProductTradePrice', $nsRam)
        $w.WriteElementString('ram', 'ChargeAmount', $nsRam, (Format-CiiDecimal -Value $Model.HourlyRate -Decimals 2))
        $w.WriteEndElement()
        $w.WriteEndElement()

        $w.WriteStartElement('ram', 'SpecifiedLineTradeDelivery', $nsRam)
        $w.WriteStartElement('ram', 'BilledQuantity', $nsRam)
        $w.WriteAttributeString('unitCode', 'HUR')
        $w.WriteString((Format-CiiDecimal -Value $Model.Hours -Decimals -1))
        $w.WriteEndElement()
        $w.WriteEndElement()

        $w.WriteStartElement('ram', 'SpecifiedLineTradeSettlement', $nsRam)
        $w.WriteStartElement('ram', 'ApplicableTradeTax', $nsRam)
        $w.WriteElementString('ram', 'TypeCode', $nsRam, 'VAT')
        $w.WriteElementString('ram', 'CategoryCode', $nsRam, 'S')
        $w.WriteElementString('ram', 'RateApplicablePercent', $nsRam, (Format-CiiDecimal -Value $Model.VatRate -Decimals -1))
        $w.WriteEndElement()
        $w.WriteStartElement('ram', 'SpecifiedTradeSettlementLineMonetarySummation', $nsRam)
        $w.WriteElementString('ram', 'LineTotalAmount', $nsRam, (Format-CiiDecimal -Value $Model.NetAmount -Decimals 2))
        $w.WriteEndElement()
        $w.WriteEndElement()

        $w.WriteEndElement() # IncludedSupplyChainTradeLineItem

        # 3.2 ApplicableHeaderTradeAgreement (Seller & Buyer)
        $w.WriteStartElement('ram', 'ApplicableHeaderTradeAgreement', $nsRam)

        $w.WriteStartElement('ram', 'SellerTradeParty', $nsRam)
        $w.WriteElementString('ram', 'Name', $nsRam, [string]$Model.Seller.name)
        $w.WriteStartElement('ram', 'PostalTradeAddress', $nsRam)
        # Strikte XSD-Reihenfolge: PostcodeCode VOR LineOne VOR CityName VOR CountryID
        $w.WriteElementString('ram', 'PostcodeCode', $nsRam, [string]$Model.Seller.postalCode)
        $w.WriteElementString('ram', 'LineOne', $nsRam, [string]$Model.Seller.street)
        $w.WriteElementString('ram', 'CityName', $nsRam, [string]$Model.Seller.city)
        $w.WriteElementString('ram', 'CountryID', $nsRam, [string]$Model.Seller.countryCode)
        $w.WriteEndElement()
        $w.WriteStartElement('ram', 'SpecifiedTaxRegistration', $nsRam)
        $w.WriteStartElement('ram', 'ID', $nsRam)
        $w.WriteAttributeString('schemeID', 'VA')
        $w.WriteString([string]$Model.Seller.vatId)
        $w.WriteEndElement()
        $w.WriteEndElement()
        $w.WriteEndElement() # SellerTradeParty

        $w.WriteStartElement('ram', 'BuyerTradeParty', $nsRam)
        $w.WriteElementString('ram', 'Name', $nsRam, [string]$Model.Buyer.name)
        $w.WriteStartElement('ram', 'PostalTradeAddress', $nsRam)
        $w.WriteElementString('ram', 'PostcodeCode', $nsRam, [string]$Model.Buyer.postalCode)
        $w.WriteElementString('ram', 'LineOne', $nsRam, [string]$Model.Buyer.street)
        $w.WriteElementString('ram', 'CityName', $nsRam, [string]$Model.Buyer.city)
        $w.WriteElementString('ram', 'CountryID', $nsRam, [string]$Model.Buyer.countryCode)
        $w.WriteEndElement()
        $w.WriteEndElement() # BuyerTradeParty

        $w.WriteEndElement() # ApplicableHeaderTradeAgreement

        # 3.3 ApplicableHeaderTradeDelivery (leer; Monatszeitraum steht in BG-14)
        $w.WriteStartElement('ram', 'ApplicableHeaderTradeDelivery', $nsRam)
        $w.WriteEndElement()

        # 3.4 ApplicableHeaderTradeSettlement (strikte XSD-Reihenfolge)
        $w.WriteStartElement('ram', 'ApplicableHeaderTradeSettlement', $nsRam)
        $w.WriteElementString('ram', 'InvoiceCurrencyCode', $nsRam, 'EUR')

        # BG-16 / BG-17: SEPA-Überweisung (58) + IBAN (+ optional AccountName & BIC)
        $w.WriteStartElement('ram', 'SpecifiedTradeSettlementPaymentMeans', $nsRam)
        $w.WriteElementString('ram', 'TypeCode', $nsRam, '58')
        $w.WriteStartElement('ram', 'PayeePartyCreditorFinancialAccount', $nsRam)
        $w.WriteElementString('ram', 'IBANID', $nsRam, [string]$Model.Bank.iban)
        if ($Model.Bank.PSObject.Properties['accountHolder'] -and -not [string]::IsNullOrWhiteSpace([string]$Model.Bank.accountHolder)) {
            $w.WriteElementString('ram', 'AccountName', $nsRam, [string]$Model.Bank.accountHolder)
        }
        $w.WriteEndElement()
        if ($Model.Bank.PSObject.Properties['bic'] -and -not [string]::IsNullOrWhiteSpace([string]$Model.Bank.bic)) {
            $w.WriteStartElement('ram', 'PayeeSpecifiedCreditorFinancialInstitution', $nsRam)
            $w.WriteElementString('ram', 'BICID', $nsRam, ([string]$Model.Bank.bic).Trim().ToUpperInvariant())
            $w.WriteEndElement()
        }
        $w.WriteEndElement() # SpecifiedTradeSettlementPaymentMeans

        # BG-23: ApplicableTradeTax (CalculatedAmount -> TypeCode -> BasisAmount -> CategoryCode -> RateApplicablePercent)
        $w.WriteStartElement('ram', 'ApplicableTradeTax', $nsRam)
        $w.WriteElementString('ram', 'CalculatedAmount', $nsRam, (Format-CiiDecimal -Value $Model.VatAmount -Decimals 2))
        $w.WriteElementString('ram', 'TypeCode', $nsRam, 'VAT')
        $w.WriteElementString('ram', 'BasisAmount', $nsRam, (Format-CiiDecimal -Value $Model.NetAmount -Decimals 2))
        $w.WriteElementString('ram', 'CategoryCode', $nsRam, 'S')
        $w.WriteElementString('ram', 'RateApplicablePercent', $nsRam, (Format-CiiDecimal -Value $Model.VatRate -Decimals -1))
        $w.WriteEndElement()

        # BG-14: BillingSpecifiedPeriod (Leistungsmonat)
        $w.WriteStartElement('ram', 'BillingSpecifiedPeriod', $nsRam)
        $w.WriteStartElement('ram', 'StartDateTime', $nsRam)
        $w.WriteStartElement('udt', 'DateTimeString', $nsUdt)
        $w.WriteAttributeString('format', '102')
        $w.WriteString((Format-CiiDate102 -Date $Model.ServiceMonth.StartDate))
        $w.WriteEndElement()
        $w.WriteEndElement()
        $w.WriteStartElement('ram', 'EndDateTime', $nsRam)
        $w.WriteStartElement('udt', 'DateTimeString', $nsUdt)
        $w.WriteAttributeString('format', '102')
        $w.WriteString((Format-CiiDate102 -Date $Model.ServiceMonth.EndDate))
        $w.WriteEndElement()
        $w.WriteEndElement()
        $w.WriteEndElement()

        # BT-20 & BT-9: SpecifiedTradePaymentTerms (Description VOR DueDateDateTime)
        $w.WriteStartElement('ram', 'SpecifiedTradePaymentTerms', $nsRam)
        $w.WriteElementString('ram', 'Description', $nsRam, [string]$Model.PaymentTermText)
        $w.WriteStartElement('ram', 'DueDateDateTime', $nsRam)
        $w.WriteStartElement('udt', 'DateTimeString', $nsUdt)
        $w.WriteAttributeString('format', '102')
        $w.WriteString((Format-CiiDate102 -Date $Model.DueDate))
        $w.WriteEndElement()
        $w.WriteEndElement()
        $w.WriteEndElement()

        # BG-22: SpecifiedTradeSettlementHeaderMonetarySummation
        $w.WriteStartElement('ram', 'SpecifiedTradeSettlementHeaderMonetarySummation', $nsRam)
        $w.WriteElementString('ram', 'LineTotalAmount', $nsRam, (Format-CiiDecimal -Value $Model.NetAmount -Decimals 2))
        $w.WriteElementString('ram', 'TaxBasisTotalAmount', $nsRam, (Format-CiiDecimal -Value $Model.NetAmount -Decimals 2))
        $w.WriteStartElement('ram', 'TaxTotalAmount', $nsRam)
        $w.WriteAttributeString('currencyID', 'EUR')
        $w.WriteString((Format-CiiDecimal -Value $Model.VatAmount -Decimals 2))
        $w.WriteEndElement()
        $w.WriteElementString('ram', 'GrandTotalAmount', $nsRam, (Format-CiiDecimal -Value $Model.GrossAmount -Decimals 2))
        $w.WriteElementString('ram', 'DuePayableAmount', $nsRam, (Format-CiiDecimal -Value $Model.GrossAmount -Decimals 2))
        $w.WriteEndElement()

        $w.WriteEndElement() # ApplicableHeaderTradeSettlement
        $w.WriteEndElement() # SupplyChainTradeTransaction
        $w.WriteEndElement() # CrossIndustryInvoice
        $w.WriteEndDocument()
        $w.Flush()

        return $ms.ToArray()
    } finally {
        $w.Dispose()
        $ms.Dispose()
    }
}
