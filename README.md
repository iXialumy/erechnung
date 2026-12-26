# erechnung

Reines **Windows PowerShell 5.1**-Tool (ohne Zusatz-Runtime), das aus **Leistungsmonat** und **geleisteten Stunden** eine rechtskonforme **ZUGFeRD 2.3 (Factur-X 1.07, Profil EN 16931)** E-Rechnung als **PDF/A-3b** im schlichten DIN-5008-Form-B-Layout erzeugt.

## Einrichtung

1. `config.example.json` nach `config.json` kopieren (`config.json` und `state.json` sind in `.gitignore`):
   ```powershell
   Copy-Item .\config.example.json .\config.json
   ```
2. In `config.json` die eigenen Stammdaten (Rechnungssteller inkl. `DE`-USt-IdNr., Auftraggeber, Bankverbindung, Ausgabeordner) eintragen. Stundensatz (`109.00`), USt (`19`) und Zahlungsziel (`30` Tage) sind bereits vorbelegt.

## Verwendung

**Mit Parametern** (Komma oder Punkt bei Stunden, auch positional `.\New-ERechnung.ps1 2026-12 142,5`):
```powershell
.\New-ERechnung.ps1 -Monat 2026-12 -Stunden 142,5
```

**Interaktiv** (fragt Leistungsmonat mit aktuellem Monat als Default und Stunden per `Read-Host` ab):
```powershell
.\New-ERechnung.ps1
```

**Optionale Parameter:**
- `-Rechnungsdatum 2026-12-31` — überschreibt das Rechnungsdatum (Standard: heute)
- `-Force` — erlaubt eine weitere Rechnung für einen bereits abgerechneten Leistungsmonat
- `-ConfigPath <pfad>` / `-StatePath <pfad>` — alternative Pfade für Konfig/Zähler

## Tests & Validierung

```powershell
.\tests\Invoke-Tests.ps1
```

Die GitHub-Actions-CI führt die Tests unter **Windows PowerShell 5.1** aus und validiert alle generierten Rechnungen automatisch gegen **veraPDF** (`--flavour 3b`) und **Mustangproject CLI** (`--action validate --no-notices`).
