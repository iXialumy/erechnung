use jiff::civil::Date;
use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use rust_decimal::Decimal;
use std::io::Cursor;

use crate::domain::calculation::calculate_invoice_totals;
use crate::domain::money::{format_amount_2dp, format_quantity, format_rate};
use crate::domain::types::{
    AllowanceCharge, BankAccount, Client, Invoice, InvoiceSnapshot,
    PAYMENT_MEANS_SEPA_CREDIT_TRANSFER, PostalAddress, SellerProfile,
};
use crate::domain::validation::validate_invoice;
use crate::error::{CoreError, CoreResult};

const NS_RSM: &str = "urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100";
const NS_QDT: &str = "urn:un:unece:uncefact:data:standard:QualifiedDataType:100";
const NS_RAM: &str =
    "urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100";
const NS_UDT: &str = "urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100";

fn xml_err<E: std::fmt::Display>(err: E) -> CoreError {
    CoreError::Xml(err.to_string())
}

fn format_date_102(date: Date) -> String {
    format!("{:04}{:02}{:02}", date.year(), date.month(), date.day())
}

fn format_unit_price(price: Decimal) -> String {
    let normalized = price.normalize();
    if normalized.scale() <= 2 {
        format_amount_2dp(normalized)
    } else {
        normalized.to_string()
    }
}

struct CiiWriter {
    inner: Writer<Cursor<Vec<u8>>>,
}

impl CiiWriter {
    fn new() -> Self {
        Self {
            inner: Writer::new_with_indent(Cursor::new(Vec::new()), ' ', 2),
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        self.inner.into_inner().into_inner()
    }

    fn write_decl(&mut self) -> CoreResult<()> {
        self.inner
            .write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))
            .map_err(xml_err)
    }

    fn start(&mut self, tag: &str) -> CoreResult<()> {
        self.inner
            .write_event(Event::Start(BytesStart::new(tag)))
            .map_err(xml_err)
    }

    fn start_with_attrs(&mut self, tag: &str, attrs: &[(&str, &str)]) -> CoreResult<()> {
        let mut el = BytesStart::new(tag);
        for (k, v) in attrs {
            el.push_attribute((*k, *v));
        }
        self.inner.write_event(Event::Start(el)).map_err(xml_err)
    }

    fn end(&mut self, tag: &str) -> CoreResult<()> {
        self.inner
            .write_event(Event::End(BytesEnd::new(tag)))
            .map_err(xml_err)
    }

    fn empty(&mut self, tag: &str) -> CoreResult<()> {
        self.inner
            .write_event(Event::Empty(BytesStart::new(tag)))
            .map_err(xml_err)
    }

    fn text_elem(&mut self, tag: &str, text: &str) -> CoreResult<()> {
        self.start(tag)?;
        self.inner
            .write_event(Event::Text(BytesText::new(text)))
            .map_err(xml_err)?;
        self.end(tag)
    }

    fn text_elem_with_attrs(
        &mut self,
        tag: &str,
        attrs: &[(&str, &str)],
        text: &str,
    ) -> CoreResult<()> {
        self.start_with_attrs(tag, attrs)?;
        self.inner
            .write_event(Event::Text(BytesText::new(text)))
            .map_err(xml_err)?;
        self.end(tag)
    }

    fn write_date_102(&mut self, wrapper_tag: &str, date: Date) -> CoreResult<()> {
        self.start(wrapper_tag)?;
        let formatted = format_date_102(date);
        self.text_elem_with_attrs("udt:DateTimeString", &[("format", "102")], &formatted)?;
        self.end(wrapper_tag)
    }

    fn write_postal_address(&mut self, addr: &PostalAddress) -> CoreResult<()> {
        // Strict CII D16B sequence: PostcodeCode -> LineOne -> LineTwo -> CityName -> CountryID
        self.start("ram:PostalTradeAddress")?;
        self.text_elem("ram:PostcodeCode", addr.postal_code.trim())?;
        self.text_elem("ram:LineOne", addr.street.trim())?;
        if let Some(line_two) = addr
            .additional_line
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.text_elem("ram:LineTwo", line_two)?;
        }
        self.text_elem("ram:CityName", addr.city.trim())?;
        self.text_elem("ram:CountryID", addr.country_code.trim())?;
        self.end("ram:PostalTradeAddress")
    }

    fn write_allowance_charge(
        &mut self,
        ac: &AllowanceCharge,
        include_category_tax: bool,
    ) -> CoreResult<()> {
        // Strict CII D16B TradeAllowanceChargeType sequence:
        // 1. ChargeIndicator/udt:Indicator
        // 2. CalculationPercent (optional)
        // 3. BasisAmount (optional)
        // 4. ActualAmount
        // 5. ReasonCode (optional, BEFORE Reason!)
        // 6. Reason (optional)
        // 7. CategoryTradeTax (document-level BG-20/BG-21 only)
        self.start("ram:SpecifiedTradeAllowanceCharge")?;
        self.start("ram:ChargeIndicator")?;
        self.text_elem(
            "udt:Indicator",
            if ac.kind.is_charge() { "true" } else { "false" },
        )?;
        self.end("ram:ChargeIndicator")?;

        if let Some(pct) = ac.calculation_percent {
            self.text_elem("ram:CalculationPercent", &format_rate(pct))?;
        }
        if let Some(basis) = ac.basis_amount {
            self.text_elem("ram:BasisAmount", &format_amount_2dp(basis))?;
        }
        self.text_elem("ram:ActualAmount", &format_amount_2dp(ac.actual_amount))?;

        if let Some(code) = ac
            .reason_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.text_elem("ram:ReasonCode", code)?;
        }
        if let Some(reason) = ac
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.text_elem("ram:Reason", reason)?;
        }

        if include_category_tax
            && let (Some(cat), Some(rate)) = (ac.tax_category, ac.vat_rate)
        {
            self.start("ram:CategoryTradeTax")?;
            self.text_elem("ram:TypeCode", "VAT")?;
            self.text_elem("ram:CategoryCode", cat.code())?;
            self.text_elem("ram:RateApplicablePercent", &format_rate(rate))?;
            self.end("ram:CategoryTradeTax")?;
        }

        self.end("ram:SpecifiedTradeAllowanceCharge")
    }
}

/// Serialize a finalized (or validated) `Invoice` + `InvoiceSnapshot` into UTF-8 (no BOM)
/// UN/CEFACT CII D16B XML supporting `ZugferdEn16931`, `XRechnungXml`, and `ZugferdXRechnung`.
pub fn serialize_cii_xml_from_snapshot(
    invoice: &Invoice,
    snapshot: &InvoiceSnapshot,
) -> CoreResult<Vec<u8>> {
    serialize_cii_xml(invoice, &snapshot.seller, &snapshot.bank_account, &snapshot.client)
}

/// Serialize an `Invoice` with its parties into UTF-8 (no BOM) UN/CEFACT CII D16B XML.
/// Validates EN 16931 & mode-gated XRechnung 3.0 rules before emitting XML.
pub fn serialize_cii_xml(
    invoice: &Invoice,
    seller: &SellerProfile,
    bank: &BankAccount,
    client: &Client,
) -> CoreResult<Vec<u8>> {
    let report = validate_invoice(invoice, seller, bank, client);
    if !report.is_valid() {
        return Err(CoreError::ValidationFailed(report));
    }

    let invoice_number = invoice
        .invoice_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            CoreError::InvalidState(
                "invoice_number must be assigned before CII XML serialization".to_string(),
            )
        })?;

    let totals = calculate_invoice_totals(
        &invoice.line_items,
        &invoice.document_allowances_charges,
        invoice.prepaid_minor,
    )?;

    let mut w = CiiWriter::new();
    w.write_decl()?;

    w.start_with_attrs(
        "rsm:CrossIndustryInvoice",
        &[
            ("xmlns:rsm", NS_RSM),
            ("xmlns:qdt", NS_QDT),
            ("xmlns:ram", NS_RAM),
            ("xmlns:udt", NS_UDT),
        ],
    )?;

    // 1. rsm:ExchangedDocumentContext (BT-23 before BT-24)
    w.start("rsm:ExchangedDocumentContext")?;
    if let Some(bt23) = invoice.output_mode.bt23_business_process_id() {
        w.start("ram:BusinessProcessSpecifiedDocumentContextParameter")?;
        w.text_elem("ram:ID", bt23)?;
        w.end("ram:BusinessProcessSpecifiedDocumentContextParameter")?;
    }
    w.start("ram:GuidelineSpecifiedDocumentContextParameter")?;
    w.text_elem("ram:ID", invoice.output_mode.bt24_guideline_id())?;
    w.end("ram:GuidelineSpecifiedDocumentContextParameter")?;
    w.end("rsm:ExchangedDocumentContext")?;

    // 2. rsm:ExchangedDocument (ID -> TypeCode -> IssueDateTime -> IncludedNote*)
    w.start("rsm:ExchangedDocument")?;
    w.text_elem("ram:ID", invoice_number)?;
    w.text_elem("ram:TypeCode", &invoice.type_code)?;
    w.write_date_102("ram:IssueDateTime", invoice.issue_date)?;
    for note in &invoice.notes {
        if !note.content.trim().is_empty() {
            w.start("ram:IncludedNote")?;
            w.text_elem("ram:Content", note.content.trim())?;
            if let Some(code) = note
                .subject_code
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                w.text_elem("ram:SubjectCode", code)?;
            }
            w.end("ram:IncludedNote")?;
        }
    }
    w.end("rsm:ExchangedDocument")?;

    // 3. rsm:SupplyChainTradeTransaction
    w.start("rsm:SupplyChainTradeTransaction")?;

    // 3.1 IncludedSupplyChainTradeLineItem (1..n, BEFORE ApplicableHeaderTradeAgreement)
    for (line, computed) in invoice.line_items.iter().zip(totals.lines.iter()) {
        w.start("ram:IncludedSupplyChainTradeLineItem")?;

        w.start("ram:AssociatedDocumentLineDocument")?;
        w.text_elem("ram:LineID", line.line_id.trim())?;
        w.end("ram:AssociatedDocumentLineDocument")?;

        w.start("ram:SpecifiedTradeProduct")?;
        w.text_elem("ram:Name", line.name.trim())?;
        if let Some(desc) = line
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            w.text_elem("ram:Description", desc)?;
        }
        w.end("ram:SpecifiedTradeProduct")?;

        w.start("ram:SpecifiedLineTradeAgreement")?;
        w.start("ram:NetPriceProductTradePrice")?;
        w.text_elem("ram:ChargeAmount", &format_unit_price(line.net_unit_price))?;
        if line.base_quantity != Decimal::ONE {
            w.text_elem_with_attrs(
                "ram:BasisQuantity",
                &[("unitCode", line.unit_code.trim())],
                &format_quantity(line.base_quantity),
            )?;
        }
        w.end("ram:NetPriceProductTradePrice")?;
        w.end("ram:SpecifiedLineTradeAgreement")?;

        w.start("ram:SpecifiedLineTradeDelivery")?;
        w.text_elem_with_attrs(
            "ram:BilledQuantity",
            &[("unitCode", line.unit_code.trim())],
            &format_quantity(line.quantity),
        )?;
        w.end("ram:SpecifiedLineTradeDelivery")?;

        // SpecifiedLineTradeSettlement:
        // ApplicableTradeTax -> BillingSpecifiedPeriod? -> SpecifiedTradeAllowanceCharge* -> SpecifiedTradeSettlementLineMonetarySummation
        w.start("ram:SpecifiedLineTradeSettlement")?;

        w.start("ram:ApplicableTradeTax")?;
        w.text_elem("ram:TypeCode", "VAT")?;
        w.text_elem("ram:CategoryCode", line.tax_category.code())?;
        w.text_elem("ram:RateApplicablePercent", &format_rate(line.vat_rate))?;
        w.end("ram:ApplicableTradeTax")?;

        if line.service_period_start.is_some() || line.service_period_end.is_some() {
            w.start("ram:BillingSpecifiedPeriod")?;
            if let Some(start) = line.service_period_start {
                w.write_date_102("ram:StartDateTime", start)?;
            }
            if let Some(end) = line.service_period_end {
                w.write_date_102("ram:EndDateTime", end)?;
            }
            w.end("ram:BillingSpecifiedPeriod")?;
        }

        for ac in &line.allowances_charges {
            w.write_allowance_charge(ac, false)?;
        }

        w.start("ram:SpecifiedTradeSettlementLineMonetarySummation")?;
        w.text_elem(
            "ram:LineTotalAmount",
            &format_amount_2dp(computed.line_net_amount),
        )?;
        w.end("ram:SpecifiedTradeSettlementLineMonetarySummation")?;

        w.end("ram:SpecifiedLineTradeSettlement")?;
        w.end("ram:IncludedSupplyChainTradeLineItem")?;
    }

    // 3.2 ApplicableHeaderTradeAgreement:
    // BuyerReference? -> SellerTradeParty -> BuyerTradeParty -> BuyerOrderReferencedDocument? -> ContractReferencedDocument?
    w.start("ram:ApplicableHeaderTradeAgreement")?;

    let effective_buyer_ref = invoice
        .buyer_reference
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            client
                .leitweg_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        });
    if let Some(buyer_ref) = effective_buyer_ref {
        w.text_elem("ram:BuyerReference", buyer_ref)?;
    }

    // SellerTradeParty: ID? -> Name -> DefinedTradeContact? -> PostalTradeAddress -> URIUniversalCommunication? -> SpecifiedTaxRegistration*
    w.start("ram:SellerTradeParty")?;
    // BR-CO-26 requires BT-29, BT-30 or BT-31. Sellers without a VAT ID, typically §19 UStG
    // Kleinunternehmer, are identified by their Steuernummer.
    if seller.vat_id.as_deref().is_none_or(|v| v.trim().is_empty())
        && let Some(tax_number) = seller.tax_number.as_deref().map(str::trim)
        && !tax_number.is_empty()
    {
        w.text_elem("ram:ID", tax_number)?;
    }
    w.text_elem("ram:Name", seller.name.trim())?;

    if let Some(contact) = &seller.contact
        && (!contact.name.trim().is_empty()
            || !contact.phone.trim().is_empty()
            || !contact.email.trim().is_empty())
    {
        w.start("ram:DefinedTradeContact")?;
        if !contact.name.trim().is_empty() {
            w.text_elem("ram:PersonName", contact.name.trim())?;
        }
        if !contact.phone.trim().is_empty() {
            w.start("ram:TelephoneUniversalCommunication")?;
            w.text_elem("ram:CompleteNumber", contact.phone.trim())?;
            w.end("ram:TelephoneUniversalCommunication")?;
        }
        if !contact.email.trim().is_empty() {
            w.start("ram:EmailURIUniversalCommunication")?;
            w.text_elem("ram:URIID", contact.email.trim())?;
            w.end("ram:EmailURIUniversalCommunication")?;
        }
        w.end("ram:DefinedTradeContact")?;
    }

    w.write_postal_address(&seller.address)?;

    if let Some(ea) = &seller.electronic_address
        && !ea.scheme_id.trim().is_empty()
        && !ea.value.trim().is_empty()
    {
        w.start("ram:URIUniversalCommunication")?;
        w.text_elem_with_attrs(
            "ram:URIID",
            &[("schemeID", ea.scheme_id.trim())],
            ea.value.trim(),
        )?;
        w.end("ram:URIUniversalCommunication")?;
    }

    if let Some(tax_num) = seller
        .tax_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        w.start("ram:SpecifiedTaxRegistration")?;
        w.text_elem_with_attrs("ram:ID", &[("schemeID", "FC")], tax_num)?;
        w.end("ram:SpecifiedTaxRegistration")?;
    }
    if let Some(vat_id) = seller
        .vat_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        w.start("ram:SpecifiedTaxRegistration")?;
        w.text_elem_with_attrs("ram:ID", &[("schemeID", "VA")], vat_id)?;
        w.end("ram:SpecifiedTaxRegistration")?;
    }
    w.end("ram:SellerTradeParty")?;

    // BuyerTradeParty: Name -> PostalTradeAddress -> URIUniversalCommunication? -> SpecifiedTaxRegistration?
    w.start("ram:BuyerTradeParty")?;
    w.text_elem("ram:Name", client.name.trim())?;
    w.write_postal_address(&client.address)?;

    if let Some(ea) = &client.electronic_address
        && !ea.scheme_id.trim().is_empty()
        && !ea.value.trim().is_empty()
    {
        w.start("ram:URIUniversalCommunication")?;
        w.text_elem_with_attrs(
            "ram:URIID",
            &[("schemeID", ea.scheme_id.trim())],
            ea.value.trim(),
        )?;
        w.end("ram:URIUniversalCommunication")?;
    }

    if let Some(vat_id) = client
        .vat_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        w.start("ram:SpecifiedTaxRegistration")?;
        w.text_elem_with_attrs("ram:ID", &[("schemeID", "VA")], vat_id)?;
        w.end("ram:SpecifiedTaxRegistration")?;
    }
    w.end("ram:BuyerTradeParty")?;

    if let Some(po_ref) = invoice
        .buyer_order_reference
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        w.start("ram:BuyerOrderReferencedDocument")?;
        w.text_elem("ram:IssuerAssignedID", po_ref)?;
        w.end("ram:BuyerOrderReferencedDocument")?;
    }

    if let Some(contract_ref) = invoice
        .contract_reference
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        w.start("ram:ContractReferencedDocument")?;
        w.text_elem("ram:IssuerAssignedID", contract_ref)?;
        w.end("ram:ContractReferencedDocument")?;
    }

    w.end("ram:ApplicableHeaderTradeAgreement")?;

    // 3.3 ApplicableHeaderTradeDelivery (empty; service period lives in BG-14)
    w.empty("ram:ApplicableHeaderTradeDelivery")?;

    // 3.4 ApplicableHeaderTradeSettlement:
    // InvoiceCurrencyCode -> SpecifiedTradeSettlementPaymentMeans -> ApplicableTradeTax+ ->
    // BillingSpecifiedPeriod? -> SpecifiedTradeAllowanceCharge* -> SpecifiedTradePaymentTerms ->
    // SpecifiedTradeSettlementHeaderMonetarySummation
    w.start("ram:ApplicableHeaderTradeSettlement")?;
    w.text_elem("ram:InvoiceCurrencyCode", &invoice.currency_code)?;

    // BG-16 / BG-17: SEPA Credit Transfer (58)
    w.start("ram:SpecifiedTradeSettlementPaymentMeans")?;
    w.text_elem("ram:TypeCode", PAYMENT_MEANS_SEPA_CREDIT_TRANSFER)?;
    w.start("ram:PayeePartyCreditorFinancialAccount")?;
    let clean_iban: String = bank
        .iban
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    w.text_elem("ram:IBANID", &clean_iban)?;
    if !bank.account_holder.trim().is_empty() {
        w.text_elem("ram:AccountName", bank.account_holder.trim())?;
    }
    w.end("ram:PayeePartyCreditorFinancialAccount")?;
    if let Some(bic) = bank
        .bic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        w.start("ram:PayeeSpecifiedCreditorFinancialInstitution")?;
        w.text_elem("ram:BICID", &bic.to_uppercase())?;
        w.end("ram:PayeeSpecifiedCreditorFinancialInstitution")?;
    }
    w.end("ram:SpecifiedTradeSettlementPaymentMeans")?;

    // BG-23: ApplicableTradeTax (1..n)
    // Strict child order: CalculatedAmount -> TypeCode -> ExemptionReason? -> BasisAmount ->
    // CategoryCode -> ExemptionReasonCode? -> RateApplicablePercent
    for vat in &totals.vat_breakdowns {
        w.start("ram:ApplicableTradeTax")?;
        w.text_elem(
            "ram:CalculatedAmount",
            &format_amount_2dp(vat.calculated_amount),
        )?;
        w.text_elem("ram:TypeCode", "VAT")?;
        if let Some(reason) = vat.exemption_reason.as_deref() {
            w.text_elem("ram:ExemptionReason", reason)?;
        }
        w.text_elem("ram:BasisAmount", &format_amount_2dp(vat.basis_amount))?;
        w.text_elem("ram:CategoryCode", vat.category.code())?;
        if let Some(code) = vat.exemption_reason_code.as_deref() {
            w.text_elem("ram:ExemptionReasonCode", code)?;
        }
        w.text_elem("ram:RateApplicablePercent", &format_rate(vat.rate_percent))?;
        w.end("ram:ApplicableTradeTax")?;
    }

    // BG-14: BillingSpecifiedPeriod
    if invoice.service_period_start.is_some() || invoice.service_period_end.is_some() {
        w.start("ram:BillingSpecifiedPeriod")?;
        if let Some(start) = invoice.service_period_start {
            w.write_date_102("ram:StartDateTime", start)?;
        }
        if let Some(end) = invoice.service_period_end {
            w.write_date_102("ram:EndDateTime", end)?;
        }
        w.end("ram:BillingSpecifiedPeriod")?;
    }

    // BG-20 / BG-21: Document-level allowances & charges (AFTER BillingSpecifiedPeriod, BEFORE PaymentTerms)
    for ac in &invoice.document_allowances_charges {
        w.write_allowance_charge(ac, true)?;
    }

    // BT-20 & BT-9: SpecifiedTradePaymentTerms (Description BEFORE DueDateDateTime)
    w.start("ram:SpecifiedTradePaymentTerms")?;
    let payment_desc = build_payment_terms_description(invoice);
    if let Some(desc) = payment_desc {
        w.text_elem("ram:Description", &desc)?;
    }
    w.write_date_102("ram:DueDateDateTime", invoice.due_date)?;
    w.end("ram:SpecifiedTradePaymentTerms")?;

    // BG-22: SpecifiedTradeSettlementHeaderMonetarySummation
    // Strict XSD order: LineTotalAmount -> ChargeTotalAmount? -> AllowanceTotalAmount? ->
    // TaxBasisTotalAmount -> TaxTotalAmount[@currencyID] -> GrandTotalAmount -> TotalPrepaidAmount? -> DuePayableAmount
    w.start("ram:SpecifiedTradeSettlementHeaderMonetarySummation")?;
    w.text_elem(
        "ram:LineTotalAmount",
        &format_amount_2dp(totals.line_total_amount),
    )?;
    if !totals.charge_total_amount.is_zero() {
        w.text_elem(
            "ram:ChargeTotalAmount",
            &format_amount_2dp(totals.charge_total_amount),
        )?;
    }
    if !totals.allowance_total_amount.is_zero() {
        w.text_elem(
            "ram:AllowanceTotalAmount",
            &format_amount_2dp(totals.allowance_total_amount),
        )?;
    }
    w.text_elem(
        "ram:TaxBasisTotalAmount",
        &format_amount_2dp(totals.tax_basis_total_amount),
    )?;
    w.text_elem_with_attrs(
        "ram:TaxTotalAmount",
        &[("currencyID", invoice.currency_code.as_str())],
        &format_amount_2dp(totals.tax_total_amount),
    )?;
    w.text_elem(
        "ram:GrandTotalAmount",
        &format_amount_2dp(totals.grand_total_amount),
    )?;
    if invoice.prepaid_minor != 0 {
        w.text_elem(
            "ram:TotalPrepaidAmount",
            &format_amount_2dp(totals.total_prepaid_amount),
        )?;
    }
    w.text_elem(
        "ram:DuePayableAmount",
        &format_amount_2dp(totals.due_payable_amount),
    )?;
    w.end("ram:SpecifiedTradeSettlementHeaderMonetarySummation")?;

    w.end("ram:ApplicableHeaderTradeSettlement")?;
    w.end("rsm:SupplyChainTradeTransaction")?;
    w.end("rsm:CrossIndustryInvoice")?;

    Ok(w.into_bytes())
}

/// Convenience helper returning the serialized CII D16B XML as a UTF-8 `String`.
pub fn serialize_cii_xml_string(
    invoice: &Invoice,
    seller: &SellerProfile,
    bank: &BankAccount,
    client: &Client,
) -> CoreResult<String> {
    let bytes = serialize_cii_xml(invoice, seller, bank, client)?;
    String::from_utf8(bytes).map_err(xml_err)
}

fn build_payment_terms_description(invoice: &Invoice) -> Option<String> {
    let base_text = invoice
        .payment_term_text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    match (base_text, &invoice.skonto) {
        (Some(text), Some(skonto)) => Some(format!("{text}\n{}", skonto.format_br_de_18())),
        (None, Some(skonto)) => Some(skonto.format_br_de_18()),
        (Some(text), None) => Some(text.to_string()),
        (None, None) => None,
    }
}
