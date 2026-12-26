# Research: PDF/A-3b- und ZUGFeRD-2.3-Erzeugung in reinem PowerShell

- **Ticket**: [iXialumy/erechnung#2](https://github.com/iXialumy/erechnung/issues/2)
- **Map**: [iXialumy/erechnung#1](https://github.com/iXialumy/erechnung/issues/1)
- **Datum**: 2026-12-26
- **Scope**: Erzeugung einer validen PDF/A-3b-Datei mit eingebetteter `factur-x.xml` (ZUGFeRD 2.3 / Factur-X 1.07.2, Profil `EN 16931`) in reinem PowerShell unter Windows ohne Zusatz-Runtime, kompatibel mit **Windows PowerShell 5.1** (.NET Framework) und **PowerShell 7+** (.NET 8/9/10).

---

## Executive Summary & Empfehlung

**Empfehlung: Ansatz 1 — Eigenständiger, minimaler PDF/A-3b-Writer in reinem PowerShell (nur .NET-BCL-APIs) + gebündeltes `sRGB2014.icc` (3 KB) + gebündelte OFL-TrueType-Schrift (z. B. Liberation Sans Regular/Bold).**

Gründe:
1. **Passt exakt zum festen Scope**: Eine 1-seitige (oder einfache mehrseitige) DIN-5008-nahe Dienstleistungsrechnung benötigt ausschließlich Text, Linien/Rahmen und eine einfache Tabelle — keine Bilder, keine Formulare, keine Transparenzen, kein komplexes Text-Shaping. Ein minimaler PDF/A-3b-Writer dafür umfasst ca. 400–600 Zeilen PowerShell.
2. **Kein Lizenz-, Binary- oder Dependency-Risiko**: Im .NET-Ökosystem sind die großen PDF-Bibliotheken entweder **AGPLv3/kommerziell** (iText 7/8, sowie **PDFsharp seit Version 6.5.0 / 7.0 Preview 2**), **End-of-Life** (**ZUGFeRD-csharp wurde am 30.11.2026 archiviert**, Nachfolger FactoorSharp ist kommerziell), oder bringen **native C++-Binaries** und eine für PowerShell unhandliche C#-Lambda-API mit (**QuestPDF**).
3. **100 % kompatibel mit Windows PowerShell 5.1, PowerShell 7+ auf Windows und PowerShell 7+ auf Linux**: Ermöglicht automatisierte CI-Validierung der generierten Rechnungen gegen **veraPDF** (PDF/A-3b) und **Mustangproject** (ZUGFeRD 2.3 EN 16931) ohne Windows-Runner-Zwang.
4. **Wichtige Korrektur zur Fragestellung**: Laut offizieller **Factur-X 1.07.2 / ZUGFeRD 2.3.2-Spezifikation (§ 5.3 & § 6.2.2)** ist in Deutschland für das Profil `EN 16931` **`/AFRelationship /Alternative`** vorgeschrieben — **nicht** `/Data` (letzteres gilt nur für `MINIMUM`/`BASIC WL`, die im deutschen B2B-Verkehr unzulässig sind).

**Fallback**: Falls künftig komplexe Layouts (HTML-Konvertierung, Bilder, komplexe Tabellen) benötigt werden, ist **`PSWriteOffice` / `OfficeIMO.Pdf`** (MIT, PowerShell 5.1 & 7+, rein verwalteter .NET-Code) die einzige MIT-lizenzierte PowerShell-Option mit Factur-X-Unterstützung — allerdings mit großem Modul-Overhead (Office-Suite) und externer veraPDF-Prüfpflicht.

---

## 1. Normative Anforderungen: PDF/A-3b (ISO 19005-3) & ZUGFeRD 2.3 / Factur-X 1.07.2

Die folgende Checkliste fasst die verbindlichen Anforderungen aus **ISO 19005-3:2012** (verifiziert gegen die **veraPDF-Validierungsregeln**) und der **Factur-X 1.07.2 / ZUGFeRD 2.3.2-Spezifikation** zusammen.

### 1.1 PDF/A-3b-Grundstruktur (ISO 19005-3:2012)

| Bereich | Normative Anforderung | Quelle |
|---|---|---|
| **Datei-Header** | Beginnt bei Byte 0 mit `%PDF-1.7` + EOL, direkt gefolgt von `%` + mindestens 4 Bytes mit Wert `> 127` (z. B. `0xE2 0xE3 0xCF 0xD3`). | ISO 19005-3 § 6.1.2; [veraPDF Rules 6.1.2-1 / 6.1.2-2](https://github-wiki-see.page/m/veraPDF/veraPDF-validation-profiles/wiki/PDFA-Parts-2-and-3-rules) |
| **Trailer `/ID`** | Trailer-Dictionary muss `/ID [<hex16> <hex16>]` (zwei nicht-leere Byte-Strings) enthalten. | ISO 19005-3 § 6.1.3; [veraPDF Rule 6.1.3-1](https://github-wiki-see.page/m/veraPDF/veraPDF-validation-profiles/wiki/PDFA-Parts-2-and-3-rules) |
| **Verbote** | Keine Verschlüsselung (`/Encrypt`), keine LZW-Kompression (`/LZWDecode`), kein JavaScript/aktive Aktionen, keine externen Dateireferenzen. | ISO 19005-3 § 6.1; Factur-X 1.07.2 § 6.1 ([PDF](https://easyfirma.net/wp-content/uploads/2024/12/1.-FACTUR-X-1.07.2-DE.pdf)) |
| **OutputIntent & ICC-Profil** | Catalog `/OutputIntents` mit `/Type /OutputIntent`, `/S /GTS_PDFA1`, `/OutputConditionIdentifier (sRGB2014)` (PDF-String, kein Name!), `/Info (sRGB2014)`, `/DestOutputProfile` → ICC-Stream mit `/N 3`. ICC-Profil muss DeviceClass `mntr` oder `prtr`, ColorSpace `RGB ` (oder `CMYK`/`GRAY`) und Version `< 5.0` haben. | ISO 19005-3 § 6.2.3; [veraPDF Rules 6.2.3-1 / 6.2.3-2](https://github-wiki-see.page/m/veraPDF/veraPDF-validation-profiles/wiki/PDFA-Parts-2-and-3-rules) |
| **Freies sRGB-Profil** | `sRGB2014.icc` der International Color Consortium (ICC v2.1, **3.024 Bytes**, DeviceClass `mntr`, ColorSpace `RGB `) darf ohne Einschränkungen kopiert, verteilt und eingebettet werden. | [ICC sRGB Registry](https://registry.color.org/rgb-registry/srgbprofiles); [ICC Profile Notice](https://localipdf.com/licenses/ICC-PROFILE-NOTICE.txt) |
| **XMP-Metadaten** | Catalog `/Metadata` als **unkomprimierter** Stream (kein `/Filter`), UTF-8, in `<?xpacket ...?>` eingeschlossen. Muss `pdfaid:part` = `3` und `pdfaid:conformance` = `B` deklarieren. Alle Felder im Trailer `/Info`-Dictionary (`Title`, `Author`, `Subject`, `Creator`, `Producer`, `CreationDate`, `ModDate`) müssen exakt mit ihren XMP-Gegenstücken (`dc:title`, `dc:creator`, `dc:description`, `xmp:CreatorTool`, `pdf:Producer`, `xmp:CreateDate`, `xmp:ModifyDate`) synchronisiert sein. | ISO 19005-3 § 6.6; [veraPDF XMP-Validation](https://lists.openpreservation.org/hyperkitty/list/users@lists.openpreservation.org/thread/YRS6LIEA5GO73GABK3LJVIOTGR562LEW/) |

### 1.2 Einbettung von `factur-x.xml` (Factur-X 1.07.2 / ZUGFeRD 2.3.2)

| Anforderung | Verbindlicher Wert für DE / EN 16931 | Quelle |
|---|---|---|
| **Dateiname** | `factur-x.xml` in `/F` und `/UF` des File-Specification-Dictionary (`BR-HYBRID-13` Fatal, `BR-HYBRID-14` Warning). | Factur-X 1.07.2 § 6.2 ([DE-Spec](https://easyfirma.net/wp-content/uploads/2024/12/1.-FACTUR-X-1.07.2-DE.pdf), [Summary](https://github.com/phax/kaltblut/blob/main/docs/2.3.2.md)) |
| **MIME-Typ** | Immer `text/xml` → im EmbeddedFile-Stream als `/Subtype /text#2Fxml`. | Factur-X 1.07.2 § 6.2 |
| **Stream `/Params`** | EmbeddedFile-Stream sollte `/Params << /Size <bytes> /ModDate (D:YYYYMMDDHHmmSS+01'00') >>` enthalten. | Factur-X 1.07.2 § 6.2 |
| **Verknüpfung im Catalog** | **Doppelt** verknüpft: (1) Dokument-Level Associated File im Catalog `/AF [ <FileSpec-Ref> ]` und (2) im Names-Tree `/Names << /EmbeddedFiles << /Names [ (factur-x.xml) <FileSpec-Ref> ] >> >>`. | Factur-X 1.07.2 § 6.2.1 |
| **`/AFRelationship`** | **In Deutschland für `BASIC`, `EN 16931`, `EXTENDED` und `XRECHNUNG` ausschließlich `/Alternative`!** (Rechtliche Begründung: „identisches Mehrstück“.) `/Data` gilt nur für `MINIMUM`/`BASIC WL` (in DE↔DE per `BR-HYBRID-DE-01`/`02` verboten). | Factur-X 1.07.2 § 5.3 (S. 24) & § 6.2.2 (`BR-HYBRID-11`) |
| **XMP-Extension-Schema** | Muss im XMP-Paket über `pdfaExtension:schemas` deklariert werden (sonst veraPDF-Fehler nach ISO 19005-3 § 6.6.2.3):<br>• `pdfaSchema:schema`: `Factur-X PDFA Extension Schema`<br>• `pdfaSchema:namespaceURI`: `urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#` (mit abschließendem `#`! Hinweis: In `BR-HYBRID-04` der Spec steht ein bekannter Transkriptionsfehler ohne `:invoice`, maßgeblich sind § 6.3.1 und die Validatoren.)<br>• `pdfaSchema:prefix`: `fx`<br>• 4 Properties (`DocumentFileName`, `DocumentType`, `Version`, `ConformanceLevel`), jeweils `valueType=Text`, `category=external`. | Factur-X 1.07.2 § 6.3.1; [normwerk PDF/A-3b Notes](https://normwerk.dev/einvoice/docs/pdf) |
| **XMP-Werte (`fx:`)** | • `fx:DocumentType`: `INVOICE`<br>• `fx:DocumentFileName`: `factur-x.xml`<br>• `fx:Version`: `1.0` (bleibt laut § 6.6 auch bei Factur-X 1.07.2 / ZUGFeRD 2.3 auf `1.0`)<br>• `fx:ConformanceLevel`: `EN 16931` (mit Leerzeichen!) | Factur-X 1.07.2 § 6.3.1 & § 6.6 (`BR-HYBRID-06..10`) |

### 1.3 TrueType-Font-Einbettung & PDF/A-3b-Fallstricke (ISO 19005-3 § 6.2.11)

1. **Alle verwendeten Schriften müssen eingebettet sein** (§ 6.2.11.4.1) — auch die 14 PDF-Standardschriften (Helvetica, Times, Courier) sind in PDF/A-3 **nicht** befreit.
2. **Nicht-symbolische TrueType-Schriften mit `/Encoding /WinAnsiEncoding`** (§ 6.2.11.6):
   - Für deutsche Rechnungen inkl. Umlaute (`äöüÄÖÜß`), `§`, `–` und Euro-Zeichen `€` (`0x80`) reicht **WinAnsiEncoding (Windows-1252)** vollständig aus — es ist kein komplexer Type0/CIDFont/Identity-H-Aufbau nötig.
   - Nach [veraPDF Rules 6.2.11.6-1 und 6.2.11.6-2](https://github-wiki-see.page/m/veraPDF/veraPDF-validation-profiles/wiki/PDFA-Parts-2-and-3-rules) muss eine nicht-symbolische TrueType-Schrift `/Encoding /WinAnsiEncoding` (oder `/MacRomanEncoding`) verwenden, und das eingebettete TTF-Programm muss eine nicht-symbolische `cmap`-Untertabelle enthalten (insb. Microsoft Unicode `(3,1)`).
3. **Konsistenz der Glyphenbreiten** ([veraPDF Rule 6.2.11.5-1](https://github-wiki-see.page/m/veraPDF/veraPDF-validation-profiles/wiki/PDFA-Parts-2-and-3-rules)):
   - Jeder Eintrag im `/Widths`-Array des Font-Dictionary muss mit der Advance-Width aus der TTF-`hmtx`-Tabelle (skaliert auf 1000 Einheiten: `Round(advanceWidth * 1000 / unitsPerEm)`) innerhalb einer Toleranz von **`<= 1` Einheit** übereinstimmen.
4. **`/ToUnicode`-CMap bei Level B**:
   - Laut ISO 19005-3 § 5.3 ist Level B (`PDF/A-3b`) von § 6.2.11.7 (`Unicode character maps`) und § 6.7 (`Tagged PDF`) ausgenommen ([ISO 19005-3:2012 Sample](https://cdn.standards.iteh.ai/samples/57229/c82288be2ba4477380a07c31c3818eef/ISO-19005-3-2012.pdf)). Dennoch ist eine kleine `/ToUnicode`-CMap für die WinAnsi-Zeichen (~30 Zeilen) empfehlenswert, damit Copy-Paste zuverlässig funktioniert und ein späterer Wechsel auf PDF/A-3u trivial bleibt.
5. **Rechtliche Einbettbarkeit (`fsType` in der OpenType `OS/2`-Tabelle)**:
   - ISO 19005-3 § 6.2.11.4.1 verlangt rechtlich einbettbare Schriften (`fsType` Bits 0–3 ≠ `0x0002` „Restricted License“, siehe [Microsoft OpenType OS/2 Spec](https://learn.microsoft.com/en-us/typography/opentype/spec/os2)).
   - **Praxis-Empfehlung**: Statt zur Laufzeit `C:\Windows\Fonts\arial.ttf` auszulesen (unterschiedliche Windows-Fontversionen, fehlend auf Linux-CI), eine **SIL-OFL-1.1-TrueType-Schrift** (z. B. *Liberation Sans* Regular + Bold, ca. 140 KB je Schnitt komprimiert) direkt im Repo bündeln. Das garantiert identische Metriken, gültige `cmap (3,1)`, saubere Lizenz und plattformübergreifende Tests.

---

## 2. Vergleich der drei Lösungsansätze

### 2.1 Übersicht

| Kriterium | Ansatz 1: Reiner PowerShell PDF/A-3b-Writer (BCL-only) | Ansatz 2: .NET-Assemblies / NuGet-DLLs via `Add-Type -Path` | Ansatz 3: Bestehende PowerShell-Module |
|---|---|---|---|
| **Zusatz-Runtime / Externe Pakete** | **Keine** (nur .NET-Standard-APIs + `sRGB2014.icc` + OFL-TTF im Repo) | Vendorte DLLs im Repo oder NuGet-Download; teils native C++-DLLs | `Install-Module` aus PSGallery (oder Vendoring eines großen Moduls) |
| **PowerShell 5.1 & 7+ Kompatibilität** | **Vollständig** (identischer Code auf PS 5.1, PS 7 Windows & PS 7 Linux) | Stark bibliotheksabhängig (TFM-Split `net472`/`netstandard2.0` vs `net8.0`/`net10.0`) | `PSWriteOffice`: 5.1 & 7+; `PSWritePDF`: 5.1 & 7+; `PSVellumPDF`: nur .NET 10 |
| **Lizenzlage** | **Unkritisch** (eigener Code + ICC-freies sRGB + SIL OFL Font) | Kritisch bei PDFsharp ≥ 6.5 (AGPL), iText (AGPL), QuestPDF (<1 M$ Community); ZUGFeRD-csharp EOL; nur OfficeIMO.Pdf ist MIT | `PSWriteOffice`: MIT; `PSWritePDF`: AGPLv3 (iText 7) |
| **PDF/A-3b + Factur-X-Kontrolle** | **100 % volle Kontrolle** über `/AFRelationship /Alternative`, XMP, OutputIntent | Hoch bei QuestPDF/iText; manuelle XMP-Hooks nötig bei PDFsharp; reifungsbedürftig bei OfficeIMO.Pdf | `PSWriteOffice`: vorhanden, aber als „groundwork“ markiert, Defaults prüfen |
| **Layout-Fähigkeit** | Genau passend für festes DIN-5008-Rechnungslayout (~400–600 LOC) | Sehr mächtig (für komplexe Berichte/Rechnungen) | Gut (PowerShell-DSL), aber unnötig großes Ökosystem |
| **Wartbarkeit** | Hoch — kein Breaking-Change-Risiko durch fremde Pakete, kleine Codebasis | Mittel bis niedrig — DLL-Updates, Binding-Konflikte, Lizenzwechsel | Mittel — Abhängigkeit von Drittmodul-Releases (z. B. PSWriteOffice 4.0 Breaking Changes) |

---

### 2.2 Detailbewertung Ansatz 1: Eigenständiger minimaler PDF/A-3b-Writer in reinem PowerShell

- **Architektur**:
  1. **Minimaler TTF-Metrik-Parser (~120 LOC)**: Liest die Tabellen `head` (`unitsPerEm`, `xMin..yMax`), `hhea` (`ascent`, `descent`, `numberOfHMetrics`), `maxp` (`numGlyphs`), `OS/2` (`fsType`, `sCapHeight`), `post` (`italicAngle`), `cmap` (Format 4, Platform 3 / Encoding 1) und `hmtx` (Advance-Widths) direkt aus dem TTF-Byte-Array. Keine Abhängigkeit von `PresentationCore` oder `System.Drawing`!
  2. **WinAnsi-Encoder (~30 LOC)**: Explizite Mapping-Tabelle für die Windows-1252-Sonderpositionen `0x80–0x9F` (u. a. `€` → `0x80`, `„` → `0x84`, `“` → `0x93`, `–` → `0x96`) und direkte Abbildung für `0x20–0x7E` / `0xA0–0xFF`. Benötigt kein `CodePagesEncodingProvider`.
  3. **Zlib-Stream-Kompressor (~25 LOC)**: `System.IO.Compression.DeflateStream` umschlossen mit 2-Byte-Zlib-Header (`0x78 0x9C`) + 4-Byte Big-Endian Adler-32-Prüfsumme für `/FlateDecode` (identisch auf .NET Framework 4.8 und .NET 8/10).
  4. **PDF-1.7-Objekt- & XRef-Serializer (~150 LOC)**: Schreibt PDF-Header (`%PDF-1.7` + 4 Binary-Bytes > 127), indirekte Objekte mit exakten Byte-Offsets (`MemoryStream`), `xref`-Tabelle, Trailer mit MD5-`/ID`, `/Info`, `/OutputIntents` (`sRGB2014.icc`), eingebettete TTF-Font-Objekte (`/Subtype /TrueType`, `/WinAnsiEncoding`, `/Widths`, `/FontDescriptor`, `/FontFile2`, optional `/ToUnicode`), `factur-x.xml` (`/Subtype /text#2Fxml`, `/AFRelationship /Alternative`, Catalog `/AF` + `/Names/EmbeddedFiles`) und unkomprimiertes XMP-Paket mit `pdfaid` + `pdfaExtension:schemas` + `fx:*`.
  5. **DIN-5008-Layout-Renderer (~150 LOC)**: Positioniert Absenderzeile, Empfängeradresse (Fensterbriefumschlag nach DIN 5008), Rechnungsmetadaten, Leistungspositionstabelle (Leistungsmonat, Stunden × 109,00 €, Netto, 19 % USt, Brutto), Zahlungshinweis und Fußzeile mit exakter Textbreitenmessung aus `hmtx` (für saubere Rechtsbündigkeit bei Beträgen!).
- **Dateigröße**: Bei Einbettung von 2 kompletten OFL-TrueType-Schnitten (Regular + Bold, Flate-komprimiert) + 3 KB ICC + XML entsteht eine ca. 250–450 KB große PDF/A-3b-Datei — für einzelne Monatsrechnungen völlig unproblematisch.
- **Risiko-Mitigation**: Da manuell serialisierte PDFs anfällig für subtile Spec-Verstöße sind (z. B. XRef-Offset-Fehler, Info/XMP-Abweichung, Breitenabweichung > 1), muss ein automatisierter CI-Check mit **veraPDF** (PDF/A-3b) und **Mustangproject** (ZUGFeRD 2.3 EN 16931) verpflichtend Teil der Teststrategie sein.

---

### 2.3 Detailbewertung Ansatz 2: .NET-Assemblies / NuGet-DLLs direkt aus PowerShell

| Bibliothek | PDF/A-3b & ZUGFeRD-Stand | Ziel-Frameworks | Lizenz (Stand 12/2026) | Bewertung für dieses Projekt |
|---|---|---|---|---|
| **PDFsharp** (`empira/PDFsharp`) | `SetPdfA(PdfAFormats.PdfA_3b)` + `EmbeddedFilesManager` erst in 6.5+/7.0-Preview brauchbar; XMP-Extension-Schema erfordert eigene Event-Hooks (`CreateDocumentMetadata`). In MIT-Versionen ≤ 6.2 laut Doku „under construction / hack“. ([Docs](https://docs.pdfsharp.net/PDFsharp/Topics/PDF-Features/Archiving.html), [Discussion #352](https://github.com/empira/PDFsharp/discussions/352)) | `net462`, `netstandard2.0`, `net8.0+` | **AGPLv3 / Kommerziell ab 6.5.0 & 7.0 Preview 2** ([License](https://docs.pdfsharp.net/General/License/License.html)) | **Ungeeignet** wegen AGPL-Lizenzwechsel ab 6.5.0 und unfertiger PDF/A-3b-Unterstützung in älteren MIT-Builds. |
| **QuestPDF** (2026.x) | **Sehr reif**: `PDFA_Conformance.PDFA_3B`, `DocumentOperation.AddAttachment`, `ExtendMetadata`; in CI gegen veraPDF & Mustangproject getestet. ([ZUGFeRD-Docs](https://questpdf.com/examples/zugferd.html)) | `net462+`, `netstandard2.0`, `net6+` ([NuGet](https://www.nuget.org/packages/QuestPDF)) | **QuestPDF Community License**: kostenlos für Einzelpersonen & Unternehmen **< 1 Mio. $ Jahresumsatz**, sonst ab 1.999 $/Jahr ([Pricing](https://questpdf.com/pricing/)) | Technisch stark, aber **schlecht für reines PowerShell**: bündelt große native C++-DLLs (`SkiaSharp`, `qpdf`, ~30–50 MB) und erfordert C#-Fluent-Lambdas (`Action<IDocumentContainer>`), die in PowerShell nur umständlich (oder über `Add-Type`-C#) nutzbar sind. |
| **iText 7 / 8** (`itext7`) | Vollständige PDF/A-3b- (`PdfADocument`) & ZUGFeRD-Unterstützung ([iText Blog](https://itextpdf.com/blog/technical-notes/creating-zugferd-itext)). | `netstandard2.0`, `net461+` | **AGPLv3 / Kommerziell** | **Ungeeignet** wegen AGPLv3-Lizenz und schwerer Abhängigkeitskette (`BouncyCastle` u. a.). |
| **ZUGFeRD-csharp** (`stephanstapel/ZUGFeRD-csharp`) | War XML-Generator (+ separates `ZUGFeRD.PDF`). | `net461`, `netstandard2.0`, `net8.0` | Apache-2.0, aber **ARCHIVIERT / EOL seit 30.11.2026** ([GitHub](https://github.com/stephanstapel/ZUGFeRD-csharp), [NuGet](https://www.nuget.org/packages/ZUGFeRD-csharp)) | **Nicht mehr für Neuprojekte geeignet** (kommerzieller Nachfolger: FactoorSharp). |
| **OfficeIMO.Pdf** (`EvotecIT/OfficeIMO`) | Rein verwalteter .NET-Code; bietet `UsePdfA`, `AddFacturXInvoiceXml`, sRGB-OutputIntent, Font-Embedding. Doku warnt explizit, generierte Dateien extern zu validieren. ([Guide](https://github.com/EvotecIT/OfficeIMO/blob/master/Docs/officeimo.pdf-guide.md), [API](https://officeimo.com/api/pdf/officeimo-pdf-pdfcreateoptions/)) | `netstandard2.0`, `net472`, `net10.0` (`net8.0` in v4.0 im Dez. 2026 gedroppt, [PR #4107](https://github.com/EvotecIT/OfficeIMO/pull/4107)) | **MIT** ([GitHub](https://github.com/EvotecIT/OfficeIMO/)) | Beste rein verwaltete MIT-Alternative, aber hoher Update-/Churn-Takt und Vendoring-Aufwand. |

**Allgemeine PowerShell-Fallstricke beim DLL-Loading**:
- Transitive NuGet-Abhängigkeiten müssen vollständig mitgeliefert oder per Bootstrap-Skript geladen werden.
- Unterschiedliche Assembly-Isolation zwischen PS 5.1 (`AppDomain`) und PS 7+ (`AssemblyLoadContext`) führt bei Versionskonflikten mit PowerShell-eigenen Assemblies zu schwer debuggbaren `FileLoadException`s.
- Binär-DLLs im Git-Repo blähen das Repository auf und erfordern manuelle Sicherheitsupdates.

---

### 2.4 Detailbewertung Ansatz 3: Bestehende PowerShell-Module

| Modul | Stand (12/2026) | PS-Versionen | PDF/A-3b & ZUGFeRD | Bewertung |
|---|---|---|---|---|
| **`PSWriteOffice`** (`EvotecIT/PSWriteOffice`, v4.0.0) | Aktiv (v4.0.0 vom 21.12.2026, MIT, [PSGallery](https://www.powershellgallery.com/packages/PSWriteOffice/4.0.0)) | PS 5.1 & PS 7+ (`Desktop`, `Core`) | Enthält `Set-OfficePdfElectronicInvoice` auf Basis von `OfficeIMO.Pdf` ([Source](https://github.com/EvotecIT/PSWriteOffice/blob/main/Sources/PSWriteOffice/Cmdlets/Pdf/SetOfficePdfElectronicInvoiceCommand.cs)). | Einzige ernsthafte Modul-Option, aber: externes `Install-Module` nötig, riesiger Funktionsumfang (Word/Excel/PPT/EPUB/Visio/etc.), Cmdlet selbst als *„groundwork“* beschrieben, Default `AFRelationship = Data` muss für DE auf `Alternative` überschrieben werden, externe veraPDF/Mustang-Prüfung erforderlich. |
| **`PSWritePDF`** (`EvotecIT/PSWritePDF`, v0.0.20) | Ungepflegt (letztes Release 10/2022, [PSGallery](https://www.powershellgallery.com/packages/PSWritePDF/0.0.19)) | PS 5.1 & PS 7+ | Basiert auf **iText 7 (AGPLv3)**, keine ZUGFeRD-/Factur-X-Cmdlets. | **Ungeeignet** (veraltet + AGPLv3). |
| **`PSVellumPDF`** (v2.0.0) | Aktiv (11/2026, [PSGallery](https://www.powershellgallery.com/packages/PSVellumPDF/2.0.0)) | **Nur .NET 10** (kein PS 5.1!) | Nur **PDF/A-2** (2b/2u/2a), **kein PDF/A-3**, kein ZUGFeRD/Factur-X. | **Ungeeignet** (weder PS 5.1 noch PDF/A-3). |
| **Dedizierte ZUGFeRD-/Factur-X-Module** | Keine auf PowerShell Gallery auffindbar. | — | — | Existieren nicht als fertige PS-Module. |

---

## 3. Kompatibilität: Windows PowerShell 5.1 (.NET Framework) vs. PowerShell 7+ (.NET 8/9/10)

Basierend auf der offiziellen Microsoft-Dokumentation ([Differences from Windows PowerShell](https://learn.microsoft.com/en-us/powershell/scripting/whats-new/differences-from-windows-powershell?view=powershell-7.6), [Add-Type](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.utility/add-type?view=powershell-7.6), [ZLibStream](https://learn.microsoft.com/en-us/dotnet/api/system.io.compression.zlibstream)):

| Thema | Windows PowerShell 5.1 (.NET Framework 4.8) | PowerShell 7+ (.NET 8 / 9 / 10) | Sichere gemeinsame Lösung |
|---|---|---|---|
| **Zlib / `/FlateDecode`** | `ZLibStream` **existiert nicht** (erst ab .NET 6). | `ZLibStream` vorhanden. | **`DeflateStream`** (beide Versionen) + 2-Byte Zlib-Header (`0x78 0x9C`) + 4-Byte Adler-32. |
| **Binärdatei schreiben/lesen** | `Set-Content -Encoding Byte` (kein `-AsByteStream`). | `Set-Content -AsByteStream` (`-Encoding Byte` entfernt!). | **`[System.IO.File]::WriteAllBytes()`** / **`ReadAllBytes()`** — identisch in beiden Versionen und deutlich schneller. |
| **UTF-8 ohne BOM** (für XML & XMP) | `Out-File -Encoding utf8` schreibt **mit BOM**. | `Out-File -Encoding utf8` schreibt **ohne BOM**. | **`[System.Text.UTF8Encoding]::new($false)`** explizit verwenden. |
| **Windows-1252 / WinAnsi** | `[Encoding]::GetEncoding(1252)` geht direkt. | Wirft Fehler ohne vorheriges `RegisterProvider([CodePagesEncodingProvider]::Instance)`. | **Eigene 25-Zeilen-WinAnsi-Mapping-Funktion** — null Provider-Abhängigkeit, läuft auch auf Linux. |
| **`Add-Type` (Inline-C#)** | Nutzt veralteten `csc.exe` (**C# 5**). | Nutzt Roslyn (**C# 12+**). | Möglichst **kein Inline-C#** (reines PowerShell reicht); falls jemals nötig, strikt auf C# 5 beschränken. |
| **Desktop-UI-Assemblies** (`PresentationCore`, `System.Drawing`) | Immer verfügbar (Windows-only). | Nur auf Windows (und teils mit `System.Drawing.Common`-Warnungen); **nicht** auf Linux. | **Komplett vermeiden** — TTF-Tabellen direkt binär parsen, sodass der Code auch in Linux-CI läuft. |
| **Zahlen- & Datumsformatierung** | .NET Framework nutzt **NLS**; auf DE-Windows ist Komma das Dezimaltrennzeichen. | .NET 8+ nutzt **ICU** (kleine Unterschiede bei Monatsabkürzungen). | Für PDF-Koordinaten & XML **immer** `[CultureInfo]::InvariantCulture`; für deutsche Monatsnamen eine **feste Lookup-Tabelle** (`Januar`..`Dezember`) statt `ToString("MMMM")`. |

---

## 4. Konkrete Konsequenzen für die nächsten Tickets

1. **Prototyp-Ticket (empfohlen vor vollständiger Implementierung)**: Ein schlanker Proof-of-Concept in reinem PowerShell (1-Seiten-PDF/A-3b mit `sRGB2014.icc`, gebündelter Liberation-Sans-TTF, eingebetteter Minimal-`factur-x.xml`, `/AFRelationship /Alternative`, `/Subtype /text#2Fxml`, XMP-Extension-Schema) sollte direkt gegen **veraPDF** (`--flavour 3b`) und **Mustangproject** (`--action validate`) verifiziert werden.
2. **Validierungs- & Teststrategie**: Da Ansatz 1 keine Windows-spezifischen APIs (`PresentationCore`, `System.Drawing`, COM) benötigt, können die Pester-Tests inkl. **veraPDF** + **Mustangproject** vollständig automatisiert unter **Linux-CI mit PowerShell 7** laufen, ergänzt um einen kurzen Windows-PowerShell-5.1-Kompatibilitätscheck.
3. **Zu bündelnde statische Assets im Repo**:
   - `sRGB2014.icc` (3.024 Bytes, ICC-frei redistribuierbar)
   - 2 TrueType-Schriftschnitte (z. B. `LiberationSans-Regular.ttf` und `LiberationSans-Bold.ttf`, SIL OFL 1.1) inkl. Lizenzdatei.

---

## 5. Quellenverzeichnis (Primärquellen)

1. **FNFE-MPE / FeRD — Factur-X 1.07.2 / ZUGFeRD 2.3.2 Spezifikation (15.11.2024)**:
   - [FeRD ZUGFeRD 2.3 Release Info](https://www.ferd-net.de/en/downloads/publications/details/zugferd-23-english)
   - [Factur-X 1.07.2 DE PDF (§ 5.3, § 6.1–6.6)](https://easyfirma.net/wp-content/uploads/2024/12/1.-FACTUR-X-1.07.2-DE.pdf)
   - [ZUGFeRD 2.3.2 / Factur-X 1.07.2 PDF Requirements Summary (`phax/kaltblut`)](https://github.com/phax/kaltblut/blob/main/docs/2.3.2.md)
2. **ISO 19005-3:2012 (PDF/A-3) & veraPDF-Validierungsregeln**:
   - [ISO 19005-3:2012 Preview (§ 5.3, § 6.2.3, § 6.2.11.4)](https://cdn.standards.iteh.ai/samples/57229/c82288be2ba4477380a07c31c3818eef/ISO-19005-3-2012.pdf)
   - [veraPDF PDF/A Parts 2 and 3 Validation Rules Wiki (6.1.2, 6.1.3, 6.2.3, 6.2.11.5, 6.2.11.6)](https://github-wiki-see.page/m/veraPDF/veraPDF-validation-profiles/wiki/PDFA-Parts-2-and-3-rules)
   - [ICC sRGB Profiles Registry (`sRGB2014.icc`)](https://registry.color.org/rgb-registry/srgbprofiles)
   - [Microsoft OpenType Spec — OS/2 Table (`fsType`)](https://learn.microsoft.com/en-us/typography/opentype/spec/os2)
3. **.NET-Bibliotheken & PowerShell-Module**:
   - [PDFsharp License (AGPLv3 Dual License ab 6.5.0 / 7.0 Preview 2)](https://docs.pdfsharp.net/General/License/License.html) & [PDFsharp Archiving/PDF/A Docs](https://docs.pdfsharp.net/PDFsharp/Topics/PDF-Features/Archiving.html)
   - [QuestPDF ZUGFeRD Example](https://questpdf.com/examples/zugferd.html), [QuestPDF Pricing/Community License](https://questpdf.com/pricing/), [QuestPDF NuGet](https://www.nuget.org/packages/QuestPDF)
   - [stephanstapel/ZUGFeRD-csharp (Archived / EOL 30.11.2026)](https://github.com/stephanstapel/ZUGFeRD-csharp)
   - [EvotecIT/OfficeIMO (`OfficeIMO.Pdf` Guide, MIT)](https://github.com/EvotecIT/OfficeIMO/blob/master/Docs/officeimo.pdf-guide.md) & [PSWriteOffice on PowerShell Gallery](https://www.powershellgallery.com/packages/PSWriteOffice/4.0.0)
   - [PSWritePDF on PowerShell Gallery](https://www.powershellgallery.com/packages/PSWritePDF/0.0.19) & [PSVellumPDF on PowerShell Gallery](https://www.powershellgallery.com/packages/PSVellumPDF/2.0.0)
4. **PowerShell 5.1 vs. PowerShell 7+**:
   - [Microsoft Learn — Differences between Windows PowerShell 5.1 and PowerShell 7.x](https://learn.microsoft.com/en-us/powershell/scripting/whats-new/differences-from-windows-powershell?view=powershell-7.6)
   - [Microsoft Learn — `Add-Type` Cmdlet](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.utility/add-type?view=powershell-7.6)
   - [Microsoft Learn — `System.IO.Compression.ZLibStream`](https://learn.microsoft.com/en-us/dotnet/api/system.io.compression.zlibstream)
