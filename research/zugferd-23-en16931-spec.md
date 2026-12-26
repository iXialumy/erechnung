# ZUGFeRD 2.3 (Factur-X 1.0.07) Profil EN 16931: Pflichtfelder, CII-XML, Rundung & CLI-Validatoren

> **Kontext**: Deutsche B2B-Dienstleistungsrechnung aus reinem PowerShell (ohne Zusatz-Runtime), 1 Position (geleistete Stunden × 109,00 € netto + 19 % USt), Leistungszeitraum = ganzer Monat, fester Auftraggeber, ohne Kunden-Sonderfelder (keine Leitweg-ID / PO-Nummer).
> **Issue**: [iXialumy/erechnung#3](https://github.com/iXialumy/erechnung/issues/3)

---

## 1. Standard- & Profil-Grundlagen

- **Format-Äquivalenz**: ZUGFeRD 2.3 (veröffentlicht 18.09.2024; Bugfix-Releases 2.3.2 / Factur-X 1.07.2) und Factur-X 1.0.07 sind technisch identisch und verwenden das gemeinsame Factur-X-Schema sowie den XML-Dateinamen `factur-x.xml` ([FeRD ZUGFeRD 2.3](https://www.ferd-net.de/en/downloads/publications/details/zugferd-23-deutsch)).
- **Profilkennung (`BT-24`)**: `urn:cen.eu:en16931:2017` im Element `rsm:ExchangedDocumentContext/ram:GuidelineSpecifiedDocumentContextParameter/ram:ID` ([CEN EN 16931 CII Schematron `BR-01`](https://github.com/ConnectingEurope/eInvoicing-EN16931/blob/master/cii/schematron/preprocessed/EN16931-CII-validation-preprocessed.sch); [Factur-X 1.07.2 / ZUGFeRD 2.3.2 Spezifikation](https://easyfirma.net/wp-content/uploads/2024/12/1.-FACTUR-X-1.07.2-DE.pdf)).
  - `ram:BusinessProcessSpecifiedDocumentContextParameter` (`BT-23`) ist im Profil EN 16931 optional (`[0..1]`) und wird ohne Sonderprozess weggelassen.
- **XML-Syntax & Namespaces**: UN/CEFACT CrossIndustryInvoice (CII) 100 (D16B; ab ZUGFeRD 2.3 mit abwärtskompatiblem SCRDM CII D22B-Profil-XSD). Maßgebliche Namespaces:
  - `xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100"`
  - `xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100"`
  - `xmlns:qdt="urn:un:unece:uncefact:data:standard:QualifiedDataType:100"`
  - `xmlns:udt="urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100"`
- **PDF/A-3b-Einbettung & XMP-Metadaten** ([Factur-X 1.07.2 / ZUGFeRD 2.3.2 Kap. 6.2](https://easyfirma.net/wp-content/uploads/2024/12/1.-FACTUR-X-1.07.2-DE.pdf); [Mustangproject `PDFValidator.java`](https://github.com/ZUGFeRD/mustangproject/blob/master/validator/src/main/java/org/mustangproject/validator/PDFValidator.java)):
  - Container: **PDF/A-3b** (oder 3a/3u), Dokumentebene-Attachment (`/AF`-Array im PDF-Catalog).
  - Dateiname: `factur-x.xml`, MIME-Type: `text/xml`, `/AFRelationship`: `/Alternative` (für `EN 16931` in Deutschland Pflicht; `/Data` gilt nur für `MINIMUM`/`BASIC WL`).
  - XMP-Namespace: `xmlns:fx="urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#"` (muss für PDF/A-3b-Konformität zusätzlich im `pdfaExtension:schemas`-Block der XMP-Metadaten deklariert werden):
    - `fx:DocumentType` = `INVOICE`
    - `fx:DocumentFileName` = `factur-x.xml`
    - `fx:Version` = `1.0`
    - `fx:ConformanceLevel` = `EN 16931`

---

## 2. Vollständige Pflichtfelder (EN 16931 + § 14 Abs. 4 UStG) & CII-XML-Mapping

Die folgende Tabelle trennt **technische EN-16931-Schematron-Pflichten** ([CEN `EN16931-CII-validation-preprocessed.sch`](https://github.com/ConnectingEurope/eInvoicing-EN16931/blob/master/cii/schematron/preprocessed/EN16931-CII-validation-preprocessed.sch)) von **steuerrechtlichen Pflichtangaben nach § 14 Abs. 4 UStG** ([gesetze-im-internet.de](https://www.gesetze-im-internet.de/ustg_1980/__14.html)).

### 2.1 Dokumentenkopf (`rsm:ExchangedDocumentContext` & `rsm:ExchangedDocument`)

| BT/BG | Bedeutung | Pflichtquelle | CII-Pfad | Beispielwert |
|---|---|---|---|---|
| `BT-24` | Profilkennung | EN 16931 (`BR-01`) | `rsm:ExchangedDocumentContext/ram:GuidelineSpecifiedDocumentContextParameter/ram:ID` | `urn:cen.eu:en16931:2017` |
| `BT-1` | Rechnungsnummer (fortlaufend, eindeutig) | EN 16931 (`BR-02`), § 14 Abs. 4 Nr. 4 UStG | `rsm:ExchangedDocument/ram:ID` | `RE-2026-0001` |
| `BT-3` | Rechnungsart-Code | EN 16931 (`BR-04`, `BR-CL-01`) | `rsm:ExchangedDocument/ram:TypeCode` | `380` |
| `BT-2` | Rechnungsdatum | EN 16931 (`BR-03`), § 14 Abs. 4 Nr. 3 UStG | `rsm:ExchangedDocument/ram:IssueDateTime/udt:DateTimeString[@format="102"]` | `20260401` |

### 2.2 Position (`rsm:SupplyChainTradeTransaction/ram:IncludedSupplyChainTradeLineItem`)

> **XSD-Reihenfolge-Falle**: In CII steht `ram:IncludedSupplyChainTradeLineItem` **vor** `ram:ApplicableHeaderTradeAgreement`, `ram:ApplicableHeaderTradeDelivery` und `ram:ApplicableHeaderTradeSettlement` ([Factur-X EN16931 RAM-XSD `SupplyChainTradeTransactionType`](https://github.com/ZUGFeRD/mustangproject/blob/master/validator/src/main/resources/schema/ZF_260/EN16931/Factur-X_EN16931_urn_un_unece_uncefact_data_standard_ReusableAggregateBusinessInformationEntity_100.xsd)).

| BT/BG | Bedeutung | Pflichtquelle | CII-Pfad (relativ zu `ram:IncludedSupplyChainTradeLineItem`) | Beispielwert |
|---|---|---|---|---|
| `BT-126` | Positionsnummer | EN 16931 (`BR-21`) | `ram:AssociatedDocumentLineDocument/ram:LineID` | `1` |
| `BT-153` | Leistungsbezeichnung | EN 16931 (`BR-25`), § 14 Abs. 4 Nr. 5 UStG | `ram:SpecifiedTradeProduct/ram:Name` | `IT-Beratung / Softwareentwicklung (März 2026)` |
| `BT-146` | Netto-Einzelpreis (Stundensatz) | EN 16931 (`BR-26`, `BR-27` ≥ 0) | `ram:SpecifiedLineTradeAgreement/ram:NetPriceProductTradePrice/ram:ChargeAmount` | `109.00` |
| `BT-129` | Geleistete Menge (Stunden) | EN 16931 (`BR-22`), § 14 Abs. 4 Nr. 5 UStG | `ram:SpecifiedLineTradeDelivery/ram:BilledQuantity` | `142.5` |
| `BT-130` | Mengeneinheit | EN 16931 (`BR-23`, `BR-CL-23`) | `ram:SpecifiedLineTradeDelivery/ram:BilledQuantity/@unitCode` | `HUR` |
| `BT-151` | USt-Kategorie der Position | EN 16931 (`BR-CO-04`, `BR-CL-18`) | `ram:SpecifiedLineTradeSettlement/ram:ApplicableTradeTax/ram:CategoryCode` (mit `ram:TypeCode` = `VAT`) | `S` |
| `BT-152` | USt-Satz der Position (%) | EN 16931 (`BR-S-05` > 0 bei `S`) | `ram:SpecifiedLineTradeSettlement/ram:ApplicableTradeTax/ram:RateApplicablePercent` | `19` (oder `19.00`) |
| `BT-131` | Netto-Positionsbetrag | EN 16931 (`BR-24`, `BR-DEC-23` ≤ 2 Dez.) | `ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeSettlementLineMonetarySummation/ram:LineTotalAmount` | `15532.50` |

### 2.3 Rechnungssteller & Empfänger (`ram:ApplicableHeaderTradeAgreement`)

| BT/BG | Bedeutung | Pflichtquelle | CII-Pfad (relativ zu `ram:ApplicableHeaderTradeAgreement`) | Hinweis |
|---|---|---|---|---|
| `BT-27` | Name Rechnungssteller | EN 16931 (`BR-06`), § 14 Abs. 4 Nr. 1 UStG | `ram:SellerTradeParty/ram:Name` | Vollständiger Name / Firma |
| `BG-5` (`BT-35..40`) | Anschrift Rechnungssteller | `BG-5` + `BT-40` EN 16931 (`BR-08`, `BR-09`); Straße/PLZ/Ort § 14 Abs. 4 Nr. 1 UStG | `ram:SellerTradeParty/ram:PostalTradeAddress` (`PostcodeCode`, `LineOne`, `CityName`, `CountryID`) | **XSD-Reihenfolge**: `PostcodeCode` **vor** `LineOne` vor `CityName` vor `CountryID`! |
| `BT-31` | USt-IdNr. Rechnungssteller | EN 16931 (`BR-S-02`, `BR-CO-26`, `BR-CO-09`), § 14 Abs. 4 Nr. 2 UStG | `ram:SellerTradeParty/ram:SpecifiedTaxRegistration/ram:ID[@schemeID="VA"]` | Format `DE` + 9 Ziffern (z. B. `DE123456789`) |
| `BT-32` | Steuernummer Rechnungssteller | Alternativ/zusätzlich zu `BT-31` (§ 14 Abs. 4 Nr. 2 UStG, `BR-S-02`) | `ram:SellerTradeParty/ram:SpecifiedTaxRegistration/ram:ID[@schemeID="FC"]` | **Achtung `BR-CO-26`** (siehe unten!) |
| `BT-44` | Name Empfänger | EN 16931 (`BR-07`), § 14 Abs. 4 Nr. 1 UStG | `ram:BuyerTradeParty/ram:Name` | Vollständiger Name / Firma |
| `BG-8` (`BT-50..55`) | Anschrift Empfänger | `BG-8` + `BT-55` EN 16931 (`BR-10`, `BR-11`); Straße/PLZ/Ort § 14 Abs. 4 Nr. 1 UStG | `ram:BuyerTradeParty/ram:PostalTradeAddress` (`PostcodeCode`, `LineOne`, `CityName`, `CountryID`) | Gleiche XSD-Reihenfolge wie `BG-5` |

**Wichtige Prüfregeln & Fallstricke bei Parteien**:
- **`BR-CO-26` (Steuernummer ohne USt-IdNr.)**: `BR-S-02` akzeptiert `BT-31` (`VA`) **oder** `BT-32` (`FC`), **aber** `BR-CO-26` verlangt auf `ram:SellerTradeParty` zwingend mindestens eines aus `ram:ID` (`BT-29`), `ram:GlobalID`, `ram:SpecifiedLegalOrganization/ram:ID` (`BT-30`) oder `ram:SpecifiedTaxRegistration/ram:ID[@schemeID='VA']` (`BT-31`). Wer als Freiberufler nur eine Steuernummer (`FC`) und keine USt-IdNr. (`VA`) hat, muss zusätzlich eine Lieferanten-ID (`BT-29`) oder Handelsregister-/Registrierungs-ID (`BT-30`) setzen, sonst schlägt `BR-CO-26` fehl ([CEN Schematron `BR-CO-26`](https://github.com/ConnectingEurope/eInvoicing-EN16931/blob/master/cii/schematron/preprocessed/EN16931-CII-validation-preprocessed.sch)).
- **Nicht verpflichtend in ZUGFeRD 2.3 EN 16931**: `BT-10` (`BuyerReference` / Leitweg-ID), `BT-34` / `BT-49` (elektronische Adresse `URIUniversalCommunication`) und `BG-6` (`DefinedTradeContact`) sind **keine** Pflichtfelder in EN 16931 (im Gegensatz zu XRechnung). Wenn `BT-34`/`BT-49` optional gesetzt werden, ist `@schemeID` (z. B. `EM` für E-Mail) nach `BR-62`/`BR-63` Pflicht.

### 2.4 Lieferung / Leistungszeitraum, Zahlung, USt-Aufschlüsselung & Summen

- `ram:ApplicableHeaderTradeDelivery` ist im Factur-X-EN16931-XSD optional (`[0..1]`), darf aber leer (`<ram:ApplicableHeaderTradeDelivery/>`) oder mit `ActualDeliverySupplyChainEvent` (`BT-72`) erscheinen. Für einen **monatlichen Leistungszeitraum** (z. B. 01.03.–31.03.2026) ist **`BG-14` (`BillingSpecifiedPeriod`)** unter `ram:ApplicableHeaderTradeSettlement` der normgerechte Ort (erfüllt § 14 Abs. 4 Nr. 6 UStG für Dauer-/Monatsleistungen).

**Strikte XSD-Reihenfolge unter `ram:ApplicableHeaderTradeSettlement`** ([RAM-XSD `HeaderTradeSettlementType`](https://github.com/ZUGFeRD/mustangproject/blob/master/validator/src/main/resources/schema/ZF_260/EN16931/Factur-X_EN16931_urn_un_unece_uncefact_data_standard_ReusableAggregateBusinessInformationEntity_100.xsd)):

| Reihenfolge | BT/BG | Bedeutung | Pflichtquelle | CII-Pfad (relativ zu `ram:ApplicableHeaderTradeSettlement`) | Beispielwert |
|---|---|---|---|---|---|
| 1 | `BT-5` | Rechnungswährung | EN 16931 (`BR-05`, `BR-CL-04`) | `ram:InvoiceCurrencyCode` | `EUR` |
| 2 | `BG-16` / `BT-81` | Zahlungsmittel-Code | Optional in EN 16931; bei Überweisung praxisüblich | `ram:SpecifiedTradeSettlementPaymentMeans/ram:TypeCode` | `58` (SEPA) |
| 2a | `BG-17` / `BT-84` | Empfänger-IBAN | EN 16931 (`BR-50`, `BR-61`: Pflicht wenn `BT-81` = `30` oder `58`) | `.../ram:PayeePartyCreditorFinancialAccount/ram:IBANID` | `DE89370400440532013000` |
| 2b | `BT-85` | Kontoinhaber | Optional | `.../ram:PayeePartyCreditorFinancialAccount/ram:AccountName` | `Max Mustermann` |
| 2c | `BT-86` | BIC | Optional | `.../ram:PayeeSpecifiedCreditorFinancialInstitution/ram:BICID` | `COBADEFFXXX` |
| 3 | `BG-23` | USt-Aufschlüsselung | EN 16931 (`BR-CO-18`, `BR-S-01`), § 14 Abs. 4 Nr. 7–8 UStG | `ram:ApplicableTradeTax` — **XSD-Reihenfolge**: `CalculatedAmount` (`BT-117`), `TypeCode` (`VAT`), `BasisAmount` (`BT-116`), `CategoryCode` (`BT-118` = `S`), `RateApplicablePercent` (`BT-119` = `19`) | `2951.18` / `VAT` / `15532.50` / `S` / `19` |
| 4 | `BG-14` (`BT-73`, `BT-74`) | Leistungszeitraum (Monat) | § 14 Abs. 4 Nr. 6 UStG; EN 16931 (`BR-CO-19`, `BR-29`: Ende ≥ Start) | `ram:BillingSpecifiedPeriod/ram:StartDateTime/udt:DateTimeString[@format="102"]` & `.../ram:EndDateTime/...` | `20260301` .. `20260331` |
| 5 | `BT-20` / `BT-9` | Zahlungsbedingungen / Fälligkeitsdatum | **EN 16931 `BR-CO-25`** (wenn `BT-115 > 0`, mind. eines von `BT-9` oder `BT-20` erforderlich!) | `ram:SpecifiedTradePaymentTerms` — **XSD-Reihenfolge**: `Description` (`BT-20`) **vor** `DueDateDateTime/udt:DateTimeString[@format="102"]` (`BT-9`) | `Zahlbar innerhalb von 14 Tagen ohne Abzug.` / `20260415` |
| 6 | `BG-22` | Dokumentensummen | EN 16931 (`BR-12`..`BR-15`, `BR-CO-10`..`16`) | `ram:SpecifiedTradeSettlementHeaderMonetarySummation` — **XSD-Reihenfolge**: `LineTotalAmount` (`BT-106`), `TaxBasisTotalAmount` (`BT-109`), `TaxTotalAmount[@currencyID="EUR"]` (`BT-110`), `GrandTotalAmount` (`BT-112`), `DuePayableAmount` (`BT-115`) | `15532.50` / `15532.50` / `2951.18` / `18483.68` / `18483.68` |

> **Hinweis zu `BR-CO-25` (Zahlungsziel)**: Die CEN-Validierungsartefakte ab v1.3.16 haben `BR-CO-25` entfernt ([ConnectingEurope/eInvoicing-EN16931#541](https://github.com/ConnectingEurope/eInvoicing-EN16931/issues/541)), die Regel ist aber **weiterhin normativ in EN 16931-1** und wird u. a. von **Factur-X / Mustangproject (`FACTUR-X_EN16931.xslt`)** geprüft ([Issue #500](https://github.com/ConnectingEurope/eInvoicing-EN16931/issues/500)). Daher immer `BT-9` (`DueDateDateTime`) und/oder `BT-20` (`Description`) setzen. Maximal 1 `SpecifiedTradePaymentTerms`-Block (`CII-SR-452`).

---

## 3. Exakte Codes & Formate

| Feld | Codeliste / Standard | Exakter Wert | Schematron-Regel |
|---|---|---|---|
| Dokumenttyp (`BT-3`) | UNTDID 1001 | `380` (Handelsrechnung) | `BR-CL-01` |
| Währung (`BT-5`, `BT-110/@currencyID`) | ISO 4217 Alpha-3 | `EUR` | `BR-CL-04` |
| Ländercode (`BT-40`, `BT-55`) | ISO 3166-1 Alpha-2 | `DE` | `BR-CL-14` |
| Mengeneinheit Stunde (`BT-130`) | UN/ECE Rec 20 (+ Rec 21) | `HUR` | `BR-CL-23` |
| USt-Kategorie Regelsteuersatz (`BT-118`, `BT-151`) | UNTDID 5305 | `S` (Standard rate); `TypeCode` = `VAT`; keine `ExemptionReason`/`ExemptionReasonCode` (`BR-S-10`) | `BR-CL-18` |
| Zahlungsmittel SEPA-Überweisung (`BT-81`) | UNTDID 4461 | `58` (SEPA credit transfer; alternativ `30` = allgemeine Überweisung) | `BR-CL-16`, `BR-50`, `BR-61` |
| Datumsformat (`BT-2`, `BT-9`, `BT-73`, `BT-74`) | UNTDID 2379 | Attribut `format="102"`, Wert `YYYYMMDD` (8 Ziffern, z. B. `20260331`) | `BR-03`, `BR-29` |
| Steuer-ID-Schema (`BT-31` / `BT-32`) | CII / EN 16931 | `schemeID="VA"` (USt-IdNr., muss mit ISO-Länderpräfix wie `DE` beginnen) / `schemeID="FC"` (Steuernummer) | `BR-S-02`, `BR-CO-09` |
| Zahlenformat (`xs:decimal`) | W3C XML Schema | Dezimalpunkt `.`, kein Tausendertrennzeichen, kein Währungssymbol (in PowerShell mit `[CultureInfo]::InvariantCulture` formatieren) | `udt.xsd` (`AmountType`, `QuantityType`, `PercentType`) |

---

## 4. Rundungsregeln nach EN 16931 bei Nachkommastunden

### 4.1 Dezimalstellen-Grenzen (EN 16931-1:2017 Schematron)

- **Geldbeträge (`BR-DEC-09`..`BR-DEC-28`, `flag="fatal"`)**: Alle Geldbeträge (`BT-131`, `BT-106`, `BT-109`, `BT-110`, `BT-112`, `BT-115`, `BT-116`, `BT-117`) dürfen **maximal 2 Nachkommastellen** haben (`string-length(substring-after(..., '.')) <= 2`) ([CEN Schematron](https://github.com/ConnectingEurope/eInvoicing-EN16931/blob/master/cii/schematron/preprocessed/EN16931-CII-validation-preprocessed.sch)).
- **Mengen (`BT-129`) & Einzelpreise (`BT-146`)**: Haben in EN 16931-1:2017 **keine** `BR-DEC`-Beschränkung auf 2 Nachkommastellen (`xs:decimal` beliebiger Genauigkeit; z. B. `142.5`, `142.25`, `142.3333`). *(Ausblick: EN 16931-1:2026 begrenzt `BT-129` künftig auf 4 Nachkommastellen — bei Stundenabrechnungen praktisch ohnehin ≤ 2–4 Stellen).*

### 4.2 Berechnungs- & Rundungskette (1 Position, 19 % USt, keine Zu-/Abschläge)

1. **Positions-Netto (`BT-131`)**: `round(BT-129 × BT-146, 2)` — kaufmännisch auf 2 Nachkommastellen gerundet (Half Away From Zero).
2. **Netto-Summen (`BT-106`, `BT-109`, `BT-116`)**: Bei 1 Position ohne Zu-/Abschläge alle exakt gleich `BT-131` (`BR-CO-10`, `BR-CO-13`, `BR-S-08`).
3. **USt-Betrag (`BT-117` und `BT-110`)**: `round(BT-116 × 19 / 100, 2)` — kaufmännisch auf 2 Nachkommastellen gerundet (`BR-CO-17`, `BR-S-09`, `BR-CO-14`).
   - *Hinweis zur Schematron-Prüfung*: `BR-S-09` und `BR-CO-17` verwenden im CEN-XPath zwar eine Toleranz von ±1,00 € (um Rundungsdifferenzen bei komplexen Rechnungen abzufedern), Empfängersysteme und Mustangprojects Arithmetik-Prüfung erwarten jedoch exakt kaufmännisch gerundete 2-Stellen-Werte.
4. **Brutto- & Zahlbetrag (`BT-112`, `BT-115`)**: `BT-109 + BT-110` (`BR-CO-15`, `BR-CO-16`) — exakte Addition zweier 2-stelliger Dezimalzahlen (kein Rundungsrest).

### 4.3 PowerShell/.NET-Falle: Banker's Rounding vs. Kaufmännisches Runden

In PowerShell/.NET verwendet `[Math]::Round($wert, 2)` standardmäßig **`MidpointRounding::ToEven` (Banker's Rounding)** und **nicht** kaufmännisches Runden! Außerdem muss zwingend mit `[decimal]` statt `[double]` gerechnet werden:

```powershell
# RICHTIG (immer [decimal] + AwayFromZero):
[decimal]$hours   = 142.5
[decimal]$rate    = 109.00
[decimal]$vatRate = 19
[decimal]$net     = [Math]::Round($hours * $rate, 2, [MidpointRounding]::AwayFromZero)
[decimal]$vat     = [Math]::Round($net * $vatRate / 100, 2, [MidpointRounding]::AwayFromZero)
[decimal]$gross   = $net + $vat
```

**Rechenbeispiele bei 109,00 €/h + 19 % USt**:

| Stunden (`BT-129`) | Exakt Netto | `BT-131`/`109`/`116` | Exakt USt (19 %) | `BT-117`/`110` (`AwayFromZero`) | `ToEven` (FALSCH!) | `BT-112`/`115` |
|---:|---:|---:|---:|---:|---:|---:|
| `142.5` | `15532.500` | `15532.50` | `2951.1750` | `2951.18` | `2951.18` | `18483.68` |
| `143.5` | `15641.500` | `15641.50` | `2971.8850` | **`2971.89`** | **`2971.88` (weicht ab!)** | `18613.39` |
| `142.25` | `15505.2500` | `15505.25` | `2945.9975` | `2946.00` | `2946.00` | `18451.25` |
| `142.33` | `15513.9700` | `15513.97` | `2947.6543` | `2947.65` | `2947.65` | `18461.62` |

---

## 5. Minimales, vollständiges CII-XML-Template (ZUGFeRD 2.3 EN 16931)

Alle Elemente stehen in der exakt von `Factur-X_EN16931` XSD verlangten `xs:sequence`-Reihenfolge:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<rsm:CrossIndustryInvoice
    xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100"
    xmlns:qdt="urn:un:unece:uncefact:data:standard:QualifiedDataType:100"
    xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100"
    xmlns:udt="urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100">
  <rsm:ExchangedDocumentContext>
    <ram:GuidelineSpecifiedDocumentContextParameter>
      <ram:ID>urn:cen.eu:en16931:2017</ram:ID>
    </ram:GuidelineSpecifiedDocumentContextParameter>
  </rsm:ExchangedDocumentContext>
  <rsm:ExchangedDocument>
    <ram:ID>RE-2026-0001</ram:ID>
    <ram:TypeCode>380</ram:TypeCode>
    <ram:IssueDateTime>
      <udt:DateTimeString format="102">20260401</udt:DateTimeString>
    </ram:IssueDateTime>
  </rsm:ExchangedDocument>
  <rsm:SupplyChainTradeTransaction>
    <ram:IncludedSupplyChainTradeLineItem>
      <ram:AssociatedDocumentLineDocument>
        <ram:LineID>1</ram:LineID>
      </ram:AssociatedDocumentLineDocument>
      <ram:SpecifiedTradeProduct>
        <ram:Name>Dienstleistungen März 2026</ram:Name>
      </ram:SpecifiedTradeProduct>
      <ram:SpecifiedLineTradeAgreement>
        <ram:NetPriceProductTradePrice>
          <ram:ChargeAmount>109.00</ram:ChargeAmount>
        </ram:NetPriceProductTradePrice>
      </ram:SpecifiedLineTradeAgreement>
      <ram:SpecifiedLineTradeDelivery>
        <ram:BilledQuantity unitCode="HUR">142.5</ram:BilledQuantity>
      </ram:SpecifiedLineTradeDelivery>
      <ram:SpecifiedLineTradeSettlement>
        <ram:ApplicableTradeTax>
          <ram:TypeCode>VAT</ram:TypeCode>
          <ram:CategoryCode>S</ram:CategoryCode>
          <ram:RateApplicablePercent>19</ram:RateApplicablePercent>
        </ram:ApplicableTradeTax>
        <ram:SpecifiedTradeSettlementLineMonetarySummation>
          <ram:LineTotalAmount>15532.50</ram:LineTotalAmount>
        </ram:SpecifiedTradeSettlementLineMonetarySummation>
      </ram:SpecifiedLineTradeSettlement>
    </ram:IncludedSupplyChainTradeLineItem>
    <ram:ApplicableHeaderTradeAgreement>
      <ram:SellerTradeParty>
        <ram:Name>Max Mustermann</ram:Name>
        <ram:PostalTradeAddress>
          <ram:PostcodeCode>10115</ram:PostcodeCode>
          <ram:LineOne>Musterstraße 1</ram:LineOne>
          <ram:CityName>Berlin</ram:CityName>
          <ram:CountryID>DE</ram:CountryID>
        </ram:PostalTradeAddress>
        <ram:SpecifiedTaxRegistration>
          <ram:ID schemeID="VA">DE123456789</ram:ID>
        </ram:SpecifiedTaxRegistration>
      </ram:SellerTradeParty>
      <ram:BuyerTradeParty>
        <ram:Name>Beispiel Auftraggeber GmbH</ram:Name>
        <ram:PostalTradeAddress>
          <ram:PostcodeCode>80331</ram:PostcodeCode>
          <ram:LineOne>Kundenweg 42</ram:LineOne>
          <ram:CityName>München</ram:CityName>
          <ram:CountryID>DE</ram:CountryID>
        </ram:PostalTradeAddress>
      </ram:BuyerTradeParty>
    </ram:ApplicableHeaderTradeAgreement>
    <ram:ApplicableHeaderTradeDelivery/>
    <ram:ApplicableHeaderTradeSettlement>
      <ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode>
      <ram:SpecifiedTradeSettlementPaymentMeans>
        <ram:TypeCode>58</ram:TypeCode>
        <ram:PayeePartyCreditorFinancialAccount>
          <ram:IBANID>DE89370400440532013000</ram:IBANID>
          <ram:AccountName>Max Mustermann</ram:AccountName>
        </ram:PayeePartyCreditorFinancialAccount>
        <ram:PayeeSpecifiedCreditorFinancialInstitution>
          <ram:BICID>COBADEFFXXX</ram:BICID>
        </ram:PayeeSpecifiedCreditorFinancialInstitution>
      </ram:SpecifiedTradeSettlementPaymentMeans>
      <ram:ApplicableTradeTax>
        <ram:CalculatedAmount>2951.18</ram:CalculatedAmount>
        <ram:TypeCode>VAT</ram:TypeCode>
        <ram:BasisAmount>15532.50</ram:BasisAmount>
        <ram:CategoryCode>S</ram:CategoryCode>
        <ram:RateApplicablePercent>19</ram:RateApplicablePercent>
      </ram:ApplicableTradeTax>
      <ram:BillingSpecifiedPeriod>
        <ram:StartDateTime>
          <udt:DateTimeString format="102">20260301</udt:DateTimeString>
        </ram:StartDateTime>
        <ram:EndDateTime>
          <udt:DateTimeString format="102">20260331</udt:DateTimeString>
        </ram:EndDateTime>
      </ram:BillingSpecifiedPeriod>
      <ram:SpecifiedTradePaymentTerms>
        <ram:Description>Zahlbar innerhalb von 14 Tagen netto.</ram:Description>
        <ram:DueDateDateTime>
          <udt:DateTimeString format="102">20260415</udt:DateTimeString>
        </ram:DueDateDateTime>
      </ram:SpecifiedTradePaymentTerms>
      <ram:SpecifiedTradeSettlementHeaderMonetarySummation>
        <ram:LineTotalAmount>15532.50</ram:LineTotalAmount>
        <ram:TaxBasisTotalAmount>15532.50</ram:TaxBasisTotalAmount>
        <ram:TaxTotalAmount currencyID="EUR">2951.18</ram:TaxTotalAmount>
        <ram:GrandTotalAmount>18483.68</ram:GrandTotalAmount>
        <ram:DuePayableAmount>18483.68</ram:DuePayableAmount>
      </ram:SpecifiedTradeSettlementHeaderMonetarySummation>
    </ram:ApplicableHeaderTradeSettlement>
  </rsm:SupplyChainTradeTransaction>
</rsm:CrossIndustryInvoice>
```

---

## 6. Kostenlose CLI-Validatoren (CI & lokale Qualitätssicherung)

Alle drei Validatoren sind Open Source, kostenlos, laufen headless auf Linux-CI-Runnern (z. B. GitHub Actions mit JDK 17/21) und benötigen **keine** Installation beim Endnutzer auf Windows:

| Tool | Lizenz | Prüfumfang | CLI-Aufruf | Exit-Codes | Besonderheiten |
|---|---|---|---|---|---|
| **Mustangproject CLI** ([ZUGFeRD/mustangproject](https://github.com/ZUGFeRD/mustangproject/releases), z. B. `Mustang-CLI-2.27.0.jar`) | Apache 2.0 | **All-in-One**: PDF/A-3 (intern via veraPDF) + XMP-Factur-X-Metadaten + Factur-X-EN16931-XSD + CEN-EN16931-Schematron + Arithmetik-Nachrechnung | `java -jar Mustang-CLI.jar --action validate --source invoice.pdf --no-notices` | `0` = valide, `-1` (`255`) = invalide, `2` = CLI-Fehler ([`Main.java`](https://github.com/ZUGFeRD/mustangproject/blob/master/Mustang-CLI/src/main/java/org/mustangproject/commandline/Main.java)) | **`--no-notices` wichtig**: Ohne Flag prüft Mustang bei EN 16931 zusätzlich XRechnung-Regeln als `notice` (z. B. fehlende Leitweg-ID). Optional `--fail-on-warnings`. |
| **veraPDF CLI** ([veraPDF/veraPDF-apps](https://github.com/veraPDF/veraPDF-apps)) | GPLv3+ / MPLv2+ | **PDF/A-3b** (ISO 19005-3: Struktur, Fonts, Farben, XMP-Extension-Schemas, AF-Einträge) | `verapdf --flavour 3b --format text invoice.pdf` | `0` = konform, `1` = nicht konform, `2+` = CLI/IO/Parse-Fehler ([veraPDF-library#1562](https://github.com/veraPDF/veraPDF-library/issues/1562)) | Referenzvalidator für PDF/A-3b; detailliertere Fehlerdiagnose als eingebettetes veraPDF beim Entwickeln eines eigenen PDF/A-3b-Writers. |
| **KoSIT Validator** ([itplr-kosit/validator](https://github.com/itplr-kosit/validator) + [validator-configuration-xrechnung](https://github.com/itplr-kosit/validator-configuration-xrechnung)) | Apache 2.0 | **Nur XML** (kein PDF-Parser): CII D16B XSD + CEN-EN16931-Schematron | `java -jar validator-standalone.jar -s scenarios.xml -r . factur-x.xml` | `0` = akzeptiert, `>0` = abgelehnt / Fehler | `scenarios.xml` enthält ein eigenes Szenario **`EN16931 (CII)`** für `urn:cen.eu:en16931:2017` — prüft **ohne** XRechnung-Regeln ([`scenarios.xml` Z. 652–694](https://github.com/itplr-kosit/validator-configuration-xrechnung/blob/master/scenarios.xml)). |

### Empfehlung für CI in `iXialumy/erechnung`

1. **Primäres CI-Gate**: **Mustangproject CLI** (`--action validate --no-notices --source <pdf>`) prüft in einem einzigen Schritt PDF/A-3b, XMP, XSD, EN-16931-Schematron und Arithmetik.
2. **Zusätzliche Absicherung**: **veraPDF CLI** (`--flavour 3b`) für tiefe PDF/A-3b-Diagnose beim Bau des PowerShell-PDF-Writers sowie optional **KoSIT Validator** auf der generierten `factur-x.xml` als unabhängige Zweitprüfung gegen das offizielle deutsche Referenz-Szenario `EN16931 (CII)`.

---

## 7. Primärquellen

- FeRD — ZUGFeRD 2.3 / Factur-X 1.0.07 Veröffentlichung: https://www.ferd-net.de/en/downloads/publications/details/zugferd-23-deutsch
- FeRD / FNFE-MPE — Factur-X 1.07.2 / ZUGFeRD 2.3.2 Spezifikation (DE): https://easyfirma.net/wp-content/uploads/2024/12/1.-FACTUR-X-1.07.2-DE.pdf
- CEN / ConnectingEurope — Offizielle EN 16931 CII Schematron-Regeln (`EN16931-CII-validation-preprocessed.sch`): https://github.com/ConnectingEurope/eInvoicing-EN16931/blob/master/cii/schematron/preprocessed/EN16931-CII-validation-preprocessed.sch
- CEN / ConnectingEurope — `BR-CO-25` Status in Schematron 1.3.16+: https://github.com/ConnectingEurope/eInvoicing-EN16931/issues/541 und https://github.com/ConnectingEurope/eInvoicing-EN16931/issues/500
- Gesetzestext § 14 UStG (Abs. 1 & Abs. 4): https://www.gesetze-im-internet.de/ustg_1980/__14.html
- Mustangproject — Factur-X EN16931 RAM-XSD, `Main.java`, `PDFValidator.java`, `XMLValidator.java`: https://github.com/ZUGFeRD/mustangproject
- KoSIT Validator & `validator-configuration-xrechnung` (`scenarios.xml`): https://github.com/itplr-kosit/validator und https://github.com/itplr-kosit/validator-configuration-xrechnung/blob/master/scenarios.xml
- veraPDF CLI & Exit-Codes: https://github.com/veraPDF/veraPDF-apps und https://github.com/veraPDF/veraPDF-library/issues/1562
