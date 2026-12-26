Set-StrictMode -Version Latest

# =============================================================================
# 1. WinAnsi (Windows-1252) Mapping — ohne CodePagesEncodingProvider (PS 5.1+)
# =============================================================================

$script:WinAnsiSpecial = @{
    0x20AC = 0x80 # €
    0x201A = 0x82 # ‚
    0x0192 = 0x83 # ƒ
    0x201E = 0x84 # „
    0x2026 = 0x85 # …
    0x2020 = 0x86 # †
    0x2021 = 0x87 # ‡
    0x02C6 = 0x88 # ˆ
    0x2030 = 0x89 # ‰
    0x0160 = 0x8A # Š
    0x2039 = 0x8B # ‹
    0x0152 = 0x8C # Œ
    0x017D = 0x8E # Ž
    0x2018 = 0x91 # ‘
    0x2019 = 0x92 # ’
    0x201C = 0x93 # “
    0x201D = 0x94 # ”
    0x2022 = 0x95 # •
    0x2013 = 0x96 # –
    0x2014 = 0x97 # —
    0x02DC = 0x98 # ˜
    0x2122 = 0x99 # ™
    0x0161 = 0x9A # š
    0x203A = 0x9B # ›
    0x0153 = 0x9C # œ
    0x017E = 0x9E # ž
    0x0178 = 0x9F # Ÿ
}

$script:WinAnsiToUnicode = @{}
for ($c = 0x20; $c -le 0x7E; $c++) { $script:WinAnsiToUnicode[$c] = $c }
for ($c = 0xA0; $c -le 0xFF; $c++) { $script:WinAnsiToUnicode[$c] = $c }
foreach ($k in $script:WinAnsiSpecial.Keys) {
    $script:WinAnsiToUnicode[$script:WinAnsiSpecial[$k]] = [int]$k
}

function ConvertTo-WinAnsiBytes {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Text)

    $bytes = [byte[]]::new($Text.Length)
    for ($i = 0; $i -lt $Text.Length; $i++) {
        $cp = [int][char]$Text[$i]
        if (($cp -ge 0x20 -and $cp -le 0x7E) -or ($cp -ge 0xA0 -and $cp -le 0xFF)) {
            $bytes[$i] = [byte]$cp
        } elseif ($script:WinAnsiSpecial.ContainsKey($cp)) {
            $bytes[$i] = [byte]$script:WinAnsiSpecial[$cp]
        } else {
            $bytes[$i] = [byte]0x3F # '?' Fallback für Zeichen außerhalb WinAnsi
        }
    }
    return ,$bytes
}

function ConvertTo-PdfHexString {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Text)

    $bytes = ConvertTo-WinAnsiBytes -Text $Text
    $sb = [System.Text.StringBuilder]::new($bytes.Length * 2 + 2)
    [void]$sb.Append('<')
    for ($i = 0; $i -lt $bytes.Length; $i++) {
        [void]$sb.Append($bytes[$i].ToString('X2'))
    }
    [void]$sb.Append('>')
    return $sb.ToString()
}

function ConvertTo-PdfLiteralString {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Text)
    # Für ASCII-Metadaten wie /Info: UTF-16BE mit BOM für volle Unicode-Sicherheit
    $enc = [System.Text.UnicodeEncoding]::new($true, $true)
    $bytes = $enc.GetBytes($Text)
    $sb = [System.Text.StringBuilder]::new($bytes.Length * 2 + 6)
    [void]$sb.Append('<FEFF')
    for ($i = 0; $i -lt $bytes.Length; $i++) {
        [void]$sb.Append($bytes[$i].ToString('X2'))
    }
    [void]$sb.Append('>')
    return $sb.ToString()
}

function Escape-XmlText {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Text)
    return [System.Security.SecurityElement]::Escape($Text)
}

# =============================================================================
# 2. Zlib-Kompressor (/FlateDecode) — PS 5.1 & PS 7 kompatibel via DeflateStream
# =============================================================================

function Compress-ZlibBytes {
    param([Parameter(Mandatory = $true)][byte[]]$Data)

    # Adler-32 Prüfsumme (RFC 1950)
    [uint32]$s1 = 1
    [uint32]$s2 = 0
    for ($i = 0; $i -lt $Data.Length; $i++) {
        $s1 = ($s1 + [uint32]$Data[$i]) % 65521
        $s2 = ($s2 + $s1) % 65521
    }
    [uint32]$adler = ($s2 -shl 16) -bor $s1

    $ms = [System.IO.MemoryStream]::new()
    try {
        # Standard Zlib Header (CMF=0x78, FLG=0x9C -> (0x78*256 + 0x9C) % 31 == 0)
        $ms.WriteByte(0x78)
        $ms.WriteByte(0x9C)

        $ds = [System.IO.Compression.DeflateStream]::new($ms, [System.IO.Compression.CompressionLevel]::Optimal, $true)
        try {
            $ds.Write($Data, 0, $Data.Length)
        } finally {
            $ds.Dispose()
        }

        # Big-Endian Adler-32 Trailer
        $ms.WriteByte([byte](($adler -shr 24) -band 0xFF))
        $ms.WriteByte([byte](($adler -shr 16) -band 0xFF))
        $ms.WriteByte([byte](($adler -shr 8) -band 0xFF))
        $ms.WriteByte([byte]($adler -band 0xFF))

        return ,$ms.ToArray()
    } finally {
        $ms.Dispose()
    }
}

# =============================================================================
# 3. Minimaler binärer TrueType-Metrik-Parser (ohne System.Drawing / WPF)
# =============================================================================

function Read-UInt16BE {
    param([byte[]]$Buf, [int]$Offset)
    return ([int]$Buf[$Offset] -shl 8) -bor [int]$Buf[$Offset + 1]
}

function Read-Int16BE {
    param([byte[]]$Buf, [int]$Offset)
    $u = ([int]$Buf[$Offset] -shl 8) -bor [int]$Buf[$Offset + 1]
    if ($u -ge 32768) { return $u - 65536 }
    return $u
}

function Read-UInt32BE {
    param([byte[]]$Buf, [int]$Offset)
    return ([uint32]$Buf[$Offset] -shl 24) -bor ([uint32]$Buf[$Offset + 1] -shl 16) -bor ([uint32]$Buf[$Offset + 2] -shl 8) -bor [uint32]$Buf[$Offset + 3]
}

function Read-TrueTypeFont {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$PostScriptName
    )

    if (-not [System.IO.File]::Exists($Path)) {
        throw "TrueType-Schriftdatei nicht gefunden: $Path"
    }

    $raw = [System.IO.File]::ReadAllBytes($Path)
    $numTables = Read-UInt16BE $raw 4
    $tables = @{}
    for ($i = 0; $i -lt $numTables; $i++) {
        $recOff = 12 + ($i * 16)
        $tag = [System.Text.Encoding]::ASCII.GetString($raw, $recOff, 4)
        $tOff = [int](Read-UInt32BE $raw ($recOff + 8))
        $tLen = [int](Read-UInt32BE $raw ($recOff + 12))
        $tables[$tag] = @{ Offset = $tOff; Length = $tLen }
    }

    foreach ($req in @('head', 'hhea', 'maxp', 'cmap', 'hmtx')) {
        if (-not $tables.ContainsKey($req)) {
            throw "TrueType-Tabelle '$req' fehlt in $Path."
        }
    }

    # head
    $headOff = $tables['head'].Offset
    $unitsPerEm = Read-UInt16BE $raw ($headOff + 18)
    $xMin = Read-Int16BE $raw ($headOff + 36)
    $yMin = Read-Int16BE $raw ($headOff + 38)
    $xMax = Read-Int16BE $raw ($headOff + 40)
    $yMax = Read-Int16BE $raw ($headOff + 42)

    # hhea
    $hheaOff = $tables['hhea'].Offset
    $ascent = Read-Int16BE $raw ($hheaOff + 4)
    $descent = Read-Int16BE $raw ($hheaOff + 6)
    $numHMetrics = Read-UInt16BE $raw ($hheaOff + 34)

    # OS/2 (CapHeight)
    $capHeight = $ascent
    if ($tables.ContainsKey('OS/2')) {
        $os2Off = $tables['OS/2'].Offset
        $os2Ver = Read-UInt16BE $raw $os2Off
        if ($os2Ver -ge 2 -and $tables['OS/2'].Length -ge 90) {
            $ch = Read-Int16BE $raw ($os2Off + 88)
            if ($ch -gt 0) { $capHeight = $ch }
        }
    }

    # hmtx: Advance-Widths je Glyph-ID
    $hmtxOff = $tables['hmtx'].Offset
    $glyphWidths = [int[]]::new($numHMetrics)
    for ($g = 0; $g -lt $numHMetrics; $g++) {
        $glyphWidths[$g] = Read-UInt16BE $raw ($hmtxOff + ($g * 4))
    }

    # cmap: Platform 3 / Encoding 1 (Windows Unicode BMP), Format 4
    $cmapOff = $tables['cmap'].Offset
    $cmapCount = Read-UInt16BE $raw ($cmapOff + 2)
    $subOff = -1
    for ($i = 0; $i -lt $cmapCount; $i++) {
        $eOff = $cmapOff + 4 + ($i * 8)
        $plat = Read-UInt16BE $raw $eOff
        $enc = Read-UInt16BE $raw ($eOff + 2)
        if ($plat -eq 3 -and $enc -eq 1) {
            $subOff = $cmapOff + [int](Read-UInt32BE $raw ($eOff + 4))
            break
        }
    }
    if ($subOff -lt 0) {
        throw "Keine Unicode-BMP-cmap (Platform 3, Encoding 1) in $Path gefunden."
    }

    $fmt = Read-UInt16BE $raw $subOff
    if ($fmt -ne 4) {
        throw "Unerwartetes cmap-Format $fmt in $Path (erwartet Format 4)."
    }

    $segCount = (Read-UInt16BE $raw ($subOff + 6)) / 2
    $endCodeOff = $subOff + 14
    $startCodeOff = $endCodeOff + ($segCount * 2) + 2
    $idDeltaOff = $startCodeOff + ($segCount * 2)
    $idRangeOff = $idDeltaOff + ($segCount * 2)

    $endCodes = [int[]]::new($segCount)
    $startCodes = [int[]]::new($segCount)
    $idDeltas = [int[]]::new($segCount)
    $idRanges = [int[]]::new($segCount)
    for ($s = 0; $s -lt $segCount; $s++) {
        $endCodes[$s] = Read-UInt16BE $raw ($endCodeOff + ($s * 2))
        $startCodes[$s] = Read-UInt16BE $raw ($startCodeOff + ($s * 2))
        $idDeltas[$s] = Read-Int16BE $raw ($idDeltaOff + ($s * 2))
        $idRanges[$s] = Read-UInt16BE $raw ($idRangeOff + ($s * 2))
    }

    # WinAnsi 32..255 -> skalierte PDF-Breite (1000 Einheiten pro Em)
    $scale = 1000.0 / [double]$unitsPerEm
    $widths = [int[]]::new(224) # 32..255
    $missingWidth = [int][Math]::Round($glyphWidths[0] * $scale)

    for ($code = 32; $code -le 255; $code++) {
        $idx = $code - 32
        if (-not $script:WinAnsiToUnicode.ContainsKey($code)) {
            $widths[$idx] = $missingWidth
            continue
        }
        $uc = [int]$script:WinAnsiToUnicode[$code]
        $gid = 0
        for ($s = 0; $s -lt $segCount; $s++) {
            if ($uc -le $endCodes[$s]) {
                if ($uc -ge $startCodes[$s]) {
                    if ($idRanges[$s] -eq 0) {
                        $gid = ($uc + $idDeltas[$s]) -band 0xFFFF
                    } else {
                        $gOff = $idRangeOff + ($s * 2) + $idRanges[$s] + (($uc - $startCodes[$s]) * 2)
                        $gVal = Read-UInt16BE $raw $gOff
                        if ($gVal -ne 0) {
                            $gid = ($gVal + $idDeltas[$s]) -band 0xFFFF
                        }
                    }
                }
                break
            }
        }
        $adv = if ($gid -lt $numHMetrics) { $glyphWidths[$gid] } else { $glyphWidths[$numHMetrics - 1] }
        $widths[$idx] = [int][Math]::Round($adv * $scale)
    }

    return [PSCustomObject]@{
        PostScriptName = $PostScriptName
        RawBytes       = $raw
        UnitsPerEm     = $unitsPerEm
        BBox           = @(
            [int][Math]::Round($xMin * $scale),
            [int][Math]::Round($yMin * $scale),
            [int][Math]::Round($xMax * $scale),
            [int][Math]::Round($yMax * $scale)
        )
        Ascent         = [int][Math]::Round($ascent * $scale)
        Descent        = [int][Math]::Round($descent * $scale)
        CapHeight      = [int][Math]::Round($capHeight * $scale)
        Widths         = $widths
        MissingWidth   = $missingWidth
    }
}

function Get-PdfTextWidth {
    param(
        [Parameter(Mandatory = $true)][PSCustomObject]$Font,
        [Parameter(Mandatory = $true)][double]$FontSize,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Text
    )

    $bytes = ConvertTo-WinAnsiBytes -Text $Text
    [double]$sum = 0
    for ($i = 0; $i -lt $bytes.Length; $i++) {
        $b = [int]$bytes[$i]
        if ($b -ge 32 -and $b -le 255) {
            $sum += $Font.Widths[$b - 32]
        } else {
            $sum += $Font.MissingWidth
        }
    }
    return ($sum * $FontSize) / 1000.0
}

function New-WinAnsiToUnicodeCMap {
    $sb = [System.Text.StringBuilder]::new()
    [void]$sb.Append("/CIDInit /ProcSet findresource begin`n")
    [void]$sb.Append("12 dict begin`n")
    [void]$sb.Append("begincmap`n")
    [void]$sb.Append("/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def`n")
    [void]$sb.Append("/CMapName /WinAnsi-ToUnicode def`n")
    [void]$sb.Append("/CMapType 2 def`n")
    [void]$sb.Append("1 begincodespacerange`n<20> <FF>`nendcodespacerange`n")

    $entries = [System.Collections.Generic.List[string]]::new()
    for ($c = 32; $c -le 255; $c++) {
        if ($script:WinAnsiToUnicode.ContainsKey($c)) {
            $u = [int]$script:WinAnsiToUnicode[$c]
            [void]$entries.Add(('<{0:X2}> <{1:X4}>' -f $c, $u))
        }
    }

    # Max 100 Einträge pro beginbfchar-Block (PDF-Spec)
    $offset = 0
    while ($offset -lt $entries.Count) {
        $chunk = [Math]::Min(100, $entries.Count - $offset)
        [void]$sb.Append("$chunk beginbfchar`n")
        for ($i = 0; $i -lt $chunk; $i++) {
            [void]$sb.Append($entries[$offset + $i]).Append("`n")
        }
        [void]$sb.Append("endbfchar`n")
        $offset += $chunk
    }

    [void]$sb.Append("endcmap`nCMapName currentdict /CMap defineresource pop`nend`nend`n")
    return [System.Text.Encoding]::ASCII.GetBytes($sb.ToString())
}

# =============================================================================
# 4. DIN-5008-Form-B-Renderer (Variante A)
# =============================================================================

function Format-DeMoney {
    param([Parameter(Mandatory = $true)][decimal]$Amount)
    $de = [System.Globalization.CultureInfo]::GetCultureInfo('de-DE')
    return $Amount.ToString('#,##0.00', $de) + ' €'
}

function Format-DeNumber {
    param([Parameter(Mandatory = $true)][decimal]$Value)
    $de = [System.Globalization.CultureInfo]::GetCultureInfo('de-DE')
    return $Value.ToString('#,##0.00', $de)
}

function Format-DeDate {
    param([Parameter(Mandatory = $true)][DateTime]$Date)
    return $Date.ToString('dd.MM.yyyy', [System.Globalization.CultureInfo]::InvariantCulture)
}

function Format-IbanDisplay {
    param([Parameter(Mandatory = $true)][string]$Iban)
    $clean = $Iban.Trim().Replace(' ', '')
    $parts = [System.Collections.Generic.List[string]]::new()
    for ($i = 0; $i -lt $clean.Length; $i += 4) {
        $len = [Math]::Min(4, $clean.Length - $i)
        [void]$parts.Add($clean.Substring($i, $len))
    }
    return ($parts -join ' ')
}

function New-Din5008VariantAContentStream {
    param(
        [Parameter(Mandatory = $true)][PSCustomObject]$Model,
        [Parameter(Mandatory = $true)][PSCustomObject]$FontRegular,
        [Parameter(Mandatory = $true)][PSCustomObject]$FontBold
    )

    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $sb = [System.Text.StringBuilder]::new()

    # A4: 210mm x 297mm = 595.28 x 841.89 pt (1 mm = 2.83464567 pt)
    $mm = 2.83464567
    $pageH = 841.89
    $left = 25.0 * $mm      # 70.87 pt (DIN 5008)
    $right = 190.0 * $mm    # 538.58 pt (20 mm rechter Rand)

    # Hilfsfunktionen (Top-Down in mm -> PDF Bottom-Up in pt)
    $addLine = {
        param([double]$x1, [double]$yMm1, [double]$x2, [double]$yMm2, [double]$w, [double]$gray)
        $py1 = $pageH - ($yMm1 * $mm)
        $py2 = $pageH - ($yMm2 * $mm)
        [void]$sb.AppendFormat($inv, "{0:0.###} {0:0.###} {0:0.###} RG {1:0.###} w {2:0.##} {3:0.##} m {4:0.##} {5:0.##} l S`n", $gray, $w, $x1, $py1, $x2, $py2)
    }

    $addText = {
        param([string]$fontKey, [double]$size, [double]$x, [double]$yMm, [string]$text, [double]$gray)
        $py = $pageH - ($yMm * $mm)
        $hex = ConvertTo-PdfHexString -Text $text
        [void]$sb.AppendFormat($inv, "{0:0.###} {0:0.###} {0:0.###} rg BT /{1} {2:0.##} Tf {3:0.##} {4:0.##} Td {5} Tj ET`n", $gray, $fontKey, $size, $x, $py, $hex)
    }

    $addTextRight = {
        param([string]$fontKey, [PSCustomObject]$fontObj, [double]$size, [double]$xRight, [double]$yMm, [string]$text, [double]$gray)
        $tw = Get-PdfTextWidth -Font $fontObj -FontSize $size -Text $text
        & $addText $fontKey $size ($xRight - $tw) $yMm $text $gray
    }

    # DIN-5008 Falz- und Lochmarken (links am Rand)
    & $addLine (3.0 * $mm) 105.0 (7.0 * $mm) 105.0 0.4 0.72
    & $addLine (3.0 * $mm) 148.5 (8.5 * $mm) 148.5 0.4 0.72
    & $addLine (3.0 * $mm) 210.0 (7.0 * $mm) 210.0 0.4 0.72

    # --- Briefkopf ---
    & $addText 'F2' 15.0 $left 20.5 ([string]$Model.Seller.name) 0.07
    if ($Model.Seller.PSObject.Properties['subtitle'] -and -not [string]::IsNullOrWhiteSpace([string]$Model.Seller.subtitle)) {
        & $addText 'F1' 8.5 $left 25.2 ([string]$Model.Seller.subtitle) 0.35
    }

    $headerRight1 = "{0} · {1} {2}" -f $Model.Seller.street, $Model.Seller.postalCode, $Model.Seller.city
    $headerRight2 = if ($Model.Seller.PSObject.Properties['email'] -and -not [string]::IsNullOrWhiteSpace([string]$Model.Seller.email)) {
        "{0} · USt-IdNr. {1}" -f $Model.Seller.email, $Model.Seller.vatId
    } else {
        "USt-IdNr. {0}" -f $Model.Seller.vatId
    }
    & $addTextRight 'F1' $FontRegular 8.5 $right 20.0 $headerRight1 0.35
    & $addTextRight 'F1' $FontRegular 8.5 $right 24.2 $headerRight2 0.35
    & $addLine $left 29.5 $right 29.5 0.8 0.15

    # --- DIN 5008 Form B Adressfeld (ab 45 mm von oben) ---
    $returnLine = "{0} · {1} · {2} {3}" -f $Model.Seller.name, $Model.Seller.street, $Model.Seller.postalCode, $Model.Seller.city
    & $addText 'F1' 7.2 $left 47.0 $returnLine 0.38
    & $addLine $left 48.5 ($left + 85.0 * $mm) 48.5 0.5 0.60

    & $addText 'F2' 10.0 $left 54.0 ([string]$Model.Buyer.name) 0.07
    & $addText 'F1' 10.0 $left 59.0 ([string]$Model.Buyer.street) 0.07
    & $addText 'F1' 10.0 $left 64.0 ("{0} {1}" -f $Model.Buyer.postalCode, $Model.Buyer.city) 0.07
    $buyerCountryLabel = if ([string]$Model.Buyer.countryCode -eq 'DE') { 'Deutschland' } else { [string]$Model.Buyer.countryCode }
    & $addText 'F1' 10.0 $left 69.0 $buyerCountryLabel 0.07

    # --- Metadatenblock rechts neben dem Adressfeld ---
    $metaLeft = 123.0 * $mm
    $periodText = "{0} – {1}" -f (Format-DeDate $Model.ServiceMonth.StartDate), (Format-DeDate $Model.ServiceMonth.EndDate)
    $metaRows = @(
        @('Rechnungsnummer',   [string]$Model.InvoiceNumber),
        @('Rechnungsdatum',    (Format-DeDate $Model.IssueDate)),
        @('Leistungszeitraum', $periodText),
        @('Fällig am',         (Format-DeDate $Model.DueDate))
    )
    $my = 49.0
    for ($i = 0; $i -lt $metaRows.Count; $i++) {
        & $addText 'F1' 8.8 $metaLeft $my $metaRows[$i][0] 0.35
        & $addTextRight 'F2' $FontBold 8.8 $right $my $metaRows[$i][1] 0.07
        if ($i -lt ($metaRows.Count - 1)) {
            & $addLine $metaLeft ($my + 2.2) $right ($my + 2.2) 0.4 0.85
        }
        $my += 6.2
    }

    # --- Überschrift & Einleitung ---
    & $addText 'F2' 14.5 $left 96.0 ("Rechnung {0}" -f $Model.InvoiceNumber) 0.07
    $intro = "Für die im Leistungszeitraum {0} {1} erbrachten Leistungen berechne ich wie vereinbart:" -f $Model.ServiceMonth.MonthName, $Model.ServiceMonth.Year
    & $addText 'F1' 9.5 $left 103.5 $intro 0.12

    # --- Positionstabelle ---
    $colPos   = $left
    $colDesc  = $left + (11.0 * $mm)
    $colQtyR  = $left + (107.0 * $mm)
    $colUnit  = $left + (111.0 * $mm)
    $colUnitR = $left + (142.0 * $mm)
    $colTotR  = $right

    $tTop = 112.0
    & $addLine $left $tTop $right $tTop 0.9 0.15
    & $addText 'F2' 8.5 $colPos ($tTop + 5.2) 'Pos.' 0.18
    & $addText 'F2' 8.5 $colDesc ($tTop + 5.2) 'Beschreibung' 0.18
    & $addTextRight 'F2' $FontBold 8.5 $colQtyR ($tTop + 5.2) 'Menge' 0.18
    & $addText 'F2' 8.5 $colUnit ($tTop + 5.2) 'Einheit' 0.18
    & $addTextRight 'F2' $FontBold 8.5 $colUnitR ($tTop + 5.2) 'Einzelpreis' 0.18
    & $addTextRight 'F2' $FontBold 8.5 $colTotR ($tTop + 5.2) 'Gesamt' 0.18
    & $addLine $left ($tTop + 7.8) $right ($tTop + 7.8) 0.9 0.15

    $rowY = $tTop + 14.5
    & $addText 'F1' 9.5 $colPos $rowY '1' 0.07
    & $addText 'F2' 9.5 $colDesc $rowY ([string]$Model.LineItemDescription) 0.07
    & $addText 'F1' 8.3 $colDesc ($rowY + 4.8) ("Leistungszeitraum: {0}" -f $periodText) 0.35
    & $addTextRight 'F1' $FontRegular 9.5 $colQtyR $rowY (Format-DeNumber $Model.Hours) 0.07
    & $addText 'F1' 9.5 $colUnit $rowY 'Std.' 0.07
    & $addTextRight 'F1' $FontRegular 9.5 $colUnitR $rowY (Format-DeMoney $Model.HourlyRate) 0.07
    & $addTextRight 'F1' $FontRegular 9.5 $colTotR $rowY (Format-DeMoney $Model.NetAmount) 0.07
    & $addLine $left ($rowY + 9.0) $right ($rowY + 9.0) 0.6 0.80

    # --- Summenblock rechtsbündig ---
    $sumLabelX = 118.0 * $mm
    $sy = $rowY + 18.0
    & $addText 'F1' 9.5 $sumLabelX $sy 'Nettobetrag' 0.12
    & $addTextRight 'F1' $FontRegular 9.5 $right $sy (Format-DeMoney $Model.NetAmount) 0.07

    $sy += 6.2
    & $addText 'F1' 9.5 $sumLabelX $sy ("Umsatzsteuer {0} %" -f (Format-CiiDecimal -Value $Model.VatRate -Decimals -1)) 0.12
    & $addTextRight 'F1' $FontRegular 9.5 $right $sy (Format-DeMoney $Model.VatAmount) 0.07

    & $addLine $sumLabelX ($sy + 3.0) $right ($sy + 3.0) 1.1 0.07
    $sy += 8.6
    & $addText 'F2' 10.5 $sumLabelX $sy 'Gesamtbetrag (Brutto)' 0.07
    & $addTextRight 'F2' $FontBold 10.5 $right $sy (Format-DeMoney $Model.GrossAmount) 0.07
    & $addLine $sumLabelX ($sy + 3.2) $right ($sy + 3.2) 1.1 0.07

    # --- Zahlungshinweis ---
    $py = $sy + 18.0
    $payLine1 = "{0} (Fällig am {1})." -f $Model.PaymentTermText.TrimEnd('.'), (Format-DeDate $Model.DueDate)
    $payLine2 = "Bitte überweisen Sie den Betrag unter Angabe der Rechnungsnummer {0} auf das unten genannte Konto." -f $Model.InvoiceNumber
    & $addText 'F2' 9.2 $left $py 'Zahlungsbedingungen:' 0.07
    & $addText 'F1' 9.2 $left ($py + 5.2) $payLine1 0.12
    & $addText 'F1' 9.2 $left ($py + 10.2) $payLine2 0.12

    # --- 3-Spalten-Fußzeile ---
    $fTop = 264.0
    & $addLine $left $fTop $right $fTop 0.6 0.55

    $fc1 = $left
    $fc2 = $left + (55.0 * $mm)
    $fc3 = $left + (116.0 * $mm)

    & $addText 'F2' 7.5 $fc1 ($fTop + 4.8) 'Rechnungssteller' 0.15
    & $addText 'F1' 7.5 $fc1 ($fTop + 8.8) ([string]$Model.Seller.name) 0.35
    & $addText 'F1' 7.5 $fc1 ($fTop + 12.6) ([string]$Model.Seller.street) 0.35
    & $addText 'F1' 7.5 $fc1 ($fTop + 16.4) ("{0} {1}" -f $Model.Seller.postalCode, $Model.Seller.city) 0.35

    & $addText 'F2' 7.5 $fc2 ($fTop + 4.8) 'Bankverbindung' 0.15
    $bankLine1 = if ($Model.Bank.PSObject.Properties['bankName'] -and -not [string]::IsNullOrWhiteSpace([string]$Model.Bank.bankName)) {
        [string]$Model.Bank.bankName
    } elseif ($Model.Bank.PSObject.Properties['accountHolder'] -and -not [string]::IsNullOrWhiteSpace([string]$Model.Bank.accountHolder)) {
        [string]$Model.Bank.accountHolder
    } else {
        [string]$Model.Seller.name
    }
    & $addText 'F1' 7.5 $fc2 ($fTop + 8.8) $bankLine1 0.35
    & $addText 'F1' 7.5 $fc2 ($fTop + 12.6) ("IBAN: {0}" -f (Format-IbanDisplay $Model.Bank.iban)) 0.35
    if ($Model.Bank.PSObject.Properties['bic'] -and -not [string]::IsNullOrWhiteSpace([string]$Model.Bank.bic)) {
        & $addText 'F1' 7.5 $fc2 ($fTop + 16.4) ("BIC: {0}" -f ([string]$Model.Bank.bic).Trim().ToUpperInvariant()) 0.35
    }

    & $addText 'F2' 7.5 $fc3 ($fTop + 4.8) 'Steuer & Kontakt' 0.15
    & $addText 'F1' 7.5 $fc3 ($fTop + 8.8) ("USt-IdNr.: {0}" -f $Model.Seller.vatId) 0.35
    $contactY = $fTop + 12.6
    if ($Model.Seller.PSObject.Properties['email'] -and -not [string]::IsNullOrWhiteSpace([string]$Model.Seller.email)) {
        & $addText 'F1' 7.5 $fc3 $contactY ("E-Mail: {0}" -f $Model.Seller.email) 0.35
        $contactY += 3.8
    }
    & $addText 'F1' 7.5 $fc3 $contactY 'ZUGFeRD 2.3 (EN 16931)' 0.35

    return [System.Text.Encoding]::ASCII.GetBytes($sb.ToString())
}

# =============================================================================
# 5. XMP-Metadaten (PDF/A-3b + Factur-X 1.07 / ZUGFeRD 2.3 Extension Schema)
# =============================================================================

function New-ZugferdXmpPacket {
    param(
        [Parameter(Mandatory = $true)][string]$Title,
        [Parameter(Mandatory = $true)][string]$Author,
        [Parameter(Mandatory = $true)][string]$Subject,
        [Parameter(Mandatory = $true)][string]$Creator,
        [Parameter(Mandatory = $true)][string]$Producer,
        [Parameter(Mandatory = $true)][string]$IsoDateUtc
    )

    $eTitle    = Escape-XmlText $Title
    $eAuthor   = Escape-XmlText $Author
    $eSubject  = Escape-XmlText $Subject
    $eCreator  = Escape-XmlText $Creator
    $eProducer = Escape-XmlText $Producer
    $bom       = [char]0xFEFF

    $xml = @"
<?xpacket begin="$bom" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
        xmlns:pdfaid="http://www.aiim.org/pdfa/ns/id/">
      <pdfaid:part>3</pdfaid:part>
      <pdfaid:conformance>B</pdfaid:conformance>
    </rdf:Description>
    <rdf:Description rdf:about=""
        xmlns:dc="http://purl.org/dc/elements/1.1/">
      <dc:title>
        <rdf:Alt>
          <rdf:li xml:lang="x-default">$eTitle</rdf:li>
        </rdf:Alt>
      </dc:title>
      <dc:creator>
        <rdf:Seq>
          <rdf:li>$eAuthor</rdf:li>
        </rdf:Seq>
      </dc:creator>
      <dc:description>
        <rdf:Alt>
          <rdf:li xml:lang="x-default">$eSubject</rdf:li>
        </rdf:Alt>
      </dc:description>
    </rdf:Description>
    <rdf:Description rdf:about=""
        xmlns:pdf="http://ns.adobe.com/pdf/1.3/">
      <pdf:Producer>$eProducer</pdf:Producer>
    </rdf:Description>
    <rdf:Description rdf:about=""
        xmlns:xmp="http://ns.adobe.com/xap/1.0/">
      <xmp:CreatorTool>$eCreator</xmp:CreatorTool>
      <xmp:CreateDate>$IsoDateUtc</xmp:CreateDate>
      <xmp:ModifyDate>$IsoDateUtc</xmp:ModifyDate>
    </rdf:Description>
    <rdf:Description rdf:about=""
        xmlns:pdfaExtension="http://www.aiim.org/pdfa/ns/extension/"
        xmlns:pdfaSchema="http://www.aiim.org/pdfa/ns/schema#"
        xmlns:pdfaProperty="http://www.aiim.org/pdfa/ns/property#">
      <pdfaExtension:schemas>
        <rdf:Bag>
          <rdf:li rdf:parseType="Resource">
            <pdfaSchema:schema>Factur-X PDFA Extension Schema</pdfaSchema:schema>
            <pdfaSchema:namespaceURI>urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#</pdfaSchema:namespaceURI>
            <pdfaSchema:prefix>fx</pdfaSchema:prefix>
            <pdfaSchema:property>
              <rdf:Seq>
                <rdf:li rdf:parseType="Resource">
                  <pdfaProperty:name>DocumentFileName</pdfaProperty:name>
                  <pdfaProperty:valueType>Text</pdfaProperty:valueType>
                  <pdfaProperty:category>external</pdfaProperty:category>
                  <pdfaProperty:description>The name of the embedded XML document</pdfaProperty:description>
                </rdf:li>
                <rdf:li rdf:parseType="Resource">
                  <pdfaProperty:name>DocumentType</pdfaProperty:name>
                  <pdfaProperty:valueType>Text</pdfaProperty:valueType>
                  <pdfaProperty:category>external</pdfaProperty:category>
                  <pdfaProperty:description>The type of the hybrid document in capital letters, e.g. INVOICE or ORDER</pdfaProperty:description>
                </rdf:li>
                <rdf:li rdf:parseType="Resource">
                  <pdfaProperty:name>Version</pdfaProperty:name>
                  <pdfaProperty:valueType>Text</pdfaProperty:valueType>
                  <pdfaProperty:category>external</pdfaProperty:category>
                  <pdfaProperty:description>The actual version of the standard applying to the embedded XML document</pdfaProperty:description>
                </rdf:li>
                <rdf:li rdf:parseType="Resource">
                  <pdfaProperty:name>ConformanceLevel</pdfaProperty:name>
                  <pdfaProperty:valueType>Text</pdfaProperty:valueType>
                  <pdfaProperty:category>external</pdfaProperty:category>
                  <pdfaProperty:description>The conformance level of the embedded XML document</pdfaProperty:description>
                </rdf:li>
              </rdf:Seq>
            </pdfaSchema:property>
          </rdf:li>
        </rdf:Bag>
      </pdfaExtension:schemas>
    </rdf:Description>
    <rdf:Description rdf:about=""
        xmlns:fx="urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#">
      <fx:DocumentType>INVOICE</fx:DocumentType>
      <fx:DocumentFileName>factur-x.xml</fx:DocumentFileName>
      <fx:Version>1.0</fx:Version>
      <fx:ConformanceLevel>EN 16931</fx:ConformanceLevel>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>
"@

    $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
    return ,$utf8NoBom.GetBytes($xml.Replace("`r`n", "`n"))
}

# =============================================================================
# 6. PDF-1.7 / PDF/A-3b Objekt- & XRef-Serializer
# =============================================================================

function Write-ZugferdPdfA3b {
    param(
        [Parameter(Mandatory = $true)][PSCustomObject]$Model,
        [Parameter(Mandatory = $true)][byte[]]$FacturXXmlBytes,
        [Parameter(Mandatory = $true)][string]$AssetsDirectory,
        [Parameter(Mandatory = $true)][string]$OutputPath
    )

    $iccPath = [System.IO.Path]::Combine($AssetsDirectory, 'sRGB.icc')
    $regPath = [System.IO.Path]::Combine($AssetsDirectory, 'fonts', 'LiberationSans-Regular.ttf')
    $bldPath = [System.IO.Path]::Combine($AssetsDirectory, 'fonts', 'LiberationSans-Bold.ttf')

    if (-not [System.IO.File]::Exists($iccPath)) {
        throw "ICC-Profil nicht gefunden: $iccPath"
    }

    $iccRaw = [System.IO.File]::ReadAllBytes($iccPath)
    $fontReg = Read-TrueTypeFont -Path $regPath -PostScriptName 'LiberationSans-Regular'
    $fontBld = Read-TrueTypeFont -Path $bldPath -PostScriptName 'LiberationSans-Bold'

    $nowUtc = [DateTime]::UtcNow
    $pdfDate = 'D:' + $nowUtc.ToString('yyyyMMddHHmmss', [System.Globalization.CultureInfo]::InvariantCulture) + 'Z'
    $isoDate = $nowUtc.ToString('yyyy-MM-ddTHH:mm:ssZ', [System.Globalization.CultureInfo]::InvariantCulture)

    $title    = "Rechnung $($Model.InvoiceNumber)"
    $author   = [string]$Model.Seller.name
    $subject  = "E-Rechnung $($Model.InvoiceNumber) ($($Model.ServiceMonth.MonthName) $($Model.ServiceMonth.Year))"
    $creator  = 'erechnung PowerShell ZUGFeRD Generator'
    $producer = 'erechnung PowerShell PDF/A-3b Writer'

    $contentRaw = New-Din5008VariantAContentStream -Model $Model -FontRegular $fontReg -FontBold $fontBld
    $contentZip = Compress-ZlibBytes -Data $contentRaw
    $iccZip     = Compress-ZlibBytes -Data $iccRaw
    $xmlZip     = Compress-ZlibBytes -Data $FacturXXmlBytes
    $regZip     = Compress-ZlibBytes -Data $fontReg.RawBytes
    $bldZip     = Compress-ZlibBytes -Data $fontBld.RawBytes
    $toUniRaw   = New-WinAnsiToUnicodeCMap
    $toUniZip   = Compress-ZlibBytes -Data $toUniRaw
    $xmpRaw     = New-ZugferdXmpPacket -Title $title -Author $author -Subject $subject -Creator $creator -Producer $producer -IsoDateUtc $isoDate

    # Objektnummern (fest & übersichtlich):
    #  1: Catalog
    #  2: Pages
    #  3: Page (A4)
    #  4: Page Content Stream
    #  5: Font Regular (/F1)
    #  6: FontDescriptor Regular
    #  7: FontFile2 Regular
    #  8: Font Bold (/F2)
    #  9: FontDescriptor Bold
    # 10: FontFile2 Bold
    # 11: ToUnicode CMap (geteilt für WinAnsi F1 & F2)
    # 12: ICC Profile Stream
    # 13: OutputIntent (GTS_PDFA1 / sRGB)
    # 14: EmbeddedFile Stream (factur-x.xml)
    # 15: FileSpec (/AFRelationship /Alternative)
    # 16: XMP Metadata Stream (unkomprimiert!)
    # 17: Info Dictionary

    $ms = [System.IO.MemoryStream]::new()
    $ascii = [System.Text.Encoding]::ASCII
    $offsets = [long[]]::new(18) # Index 1..17

    $writeStr = {
        param([string]$s)
        $b = $ascii.GetBytes($s)
        $ms.Write($b, 0, $b.Length)
    }

    $writeObj = {
        param([int]$id, [string]$dictBody)
        $offsets[$id] = $ms.Position
        & $writeStr ("$id 0 obj`n$dictBody`nendobj`n")
    }

    $writeStreamObj = {
        param([int]$id, [string]$dictInner, [byte[]]$streamBytes)
        $offsets[$id] = $ms.Position
        & $writeStr ("$id 0 obj`n<< $dictInner /Length $($streamBytes.Length) >>`nstream`n")
        $ms.Write($streamBytes, 0, $streamBytes.Length)
        & $writeStr "`nendstream`nendobj`n"
    }

    try {
        # PDF-1.7 Header + 4 Binary-Bytes > 127 (ISO 19005-3 § 6.1.2)
        & $writeStr "%PDF-1.7`n%"
        $ms.Write([byte[]]@(0xE2, 0xE3, 0xCF, 0xD3, 0x0A), 0, 5)

        # 1: Catalog
        & $writeObj 1 "<< /Type /Catalog /Pages 2 0 R /Metadata 16 0 R /OutputIntents [ 13 0 R ] /AF [ 15 0 R ] /Names << /EmbeddedFiles << /Names [ (factur-x.xml) 15 0 R ] >> >> >>"

        # 2: Pages
        & $writeObj 2 "<< /Type /Pages /Kids [ 3 0 R ] /Count 1 >>"

        # 3: Page (A4: 595.28 x 841.89 pt)
        & $writeObj 3 "<< /Type /Page /Parent 2 0 R /MediaBox [ 0 0 595.28 841.89 ] /Resources << /Font << /F1 5 0 R /F2 8 0 R >> >> /Contents 4 0 R >>"

        # 4: Page Content Stream
        & $writeStreamObj 4 "/Filter /FlateDecode" $contentZip

        # 5-7: Font Regular
        $regWidthsStr = ($fontReg.Widths -join ' ')
        $regBBoxStr = ($fontReg.BBox -join ' ')
        & $writeObj 5 "<< /Type /Font /Subtype /TrueType /BaseFont /$($fontReg.PostScriptName) /FirstChar 32 /LastChar 255 /Widths [ $regWidthsStr ] /Encoding /WinAnsiEncoding /FontDescriptor 6 0 R /ToUnicode 11 0 R >>"
        & $writeObj 6 "<< /Type /FontDescriptor /FontName /$($fontReg.PostScriptName) /Flags 32 /FontBBox [ $regBBoxStr ] /ItalicAngle 0 /Ascent $($fontReg.Ascent) /Descent $($fontReg.Descent) /CapHeight $($fontReg.CapHeight) /StemV 80 /MissingWidth $($fontReg.MissingWidth) /FontFile2 7 0 R >>"
        & $writeStreamObj 7 "/Filter /FlateDecode /Length1 $($fontReg.RawBytes.Length)" $regZip

        # 8-10: Font Bold
        $bldWidthsStr = ($fontBld.Widths -join ' ')
        $bldBBoxStr = ($fontBld.BBox -join ' ')
        & $writeObj 8 "<< /Type /Font /Subtype /TrueType /BaseFont /$($fontBld.PostScriptName) /FirstChar 32 /LastChar 255 /Widths [ $bldWidthsStr ] /Encoding /WinAnsiEncoding /FontDescriptor 9 0 R /ToUnicode 11 0 R >>"
        & $writeObj 9 "<< /Type /FontDescriptor /FontName /$($fontBld.PostScriptName) /Flags 32 /FontBBox [ $bldBBoxStr ] /ItalicAngle 0 /Ascent $($fontBld.Ascent) /Descent $($fontBld.Descent) /CapHeight $($fontBld.CapHeight) /StemV 120 /MissingWidth $($fontBld.MissingWidth) /FontFile2 10 0 R >>"
        & $writeStreamObj 10 "/Filter /FlateDecode /Length1 $($fontBld.RawBytes.Length)" $bldZip

        # 11: ToUnicode CMap
        & $writeStreamObj 11 "/Filter /FlateDecode" $toUniZip

        # 12-13: sRGB ICC Profile & OutputIntent
        & $writeStreamObj 12 "/N 3 /Filter /FlateDecode" $iccZip
        & $writeObj 13 "<< /Type /OutputIntent /S /GTS_PDFA1 /OutputConditionIdentifier (sRGB) /RegistryName (http://www.color.org) /Info (sRGB IEC61966-2.1) /DestOutputProfile 12 0 R >>"

        # 14-15: Embedded factur-x.xml + FileSpec (/AFRelationship /Alternative)
        & $writeStreamObj 14 "/Type /EmbeddedFile /Subtype /text#2Fxml /Filter /FlateDecode /Params << /Size $($FacturXXmlBytes.Length) /ModDate ($pdfDate) >>" $xmlZip
        & $writeObj 15 "<< /Type /Filespec /F (factur-x.xml) /UF (factur-x.xml) /Desc (Factur-X / ZUGFeRD 2.3 EN 16931 Invoice XML) /AFRelationship /Alternative /EF << /F 14 0 R /UF 14 0 R >> >>"

        # 16: XMP Metadata (unkomprimiert, Pflicht laut ISO 19005-3 § 6.6.2.1)
        & $writeStreamObj 16 "/Type /Metadata /Subtype /XML" $xmpRaw

        # 17: Info Dictionary (synchronisiert mit XMP)
        $infoDict = "<< /Title $(ConvertTo-PdfLiteralString $title) /Author $(ConvertTo-PdfLiteralString $author) /Subject $(ConvertTo-PdfLiteralString $subject) /Creator $(ConvertTo-PdfLiteralString $creator) /Producer $(ConvertTo-PdfLiteralString $producer) /CreationDate ($pdfDate) /ModDate ($pdfDate) >>"
        & $writeObj 17 $infoDict

        # XRef-Tabelle (exakt 20 Bytes pro Eintrag inkl. CRLF/LF)
        $xrefPos = $ms.Position
        & $writeStr "xref`n0 18`n"
        & $writeStr "0000000000 65535 f `n"
        for ($i = 1; $i -le 17; $i++) {
            & $writeStr ('{0:D10} 00000 n ' -f $offsets[$i])
            & $writeStr "`n"
        }

        # Deterministische /ID via MD5 über Rechnungsnummer + Zeitstempel
        $md5 = [System.Security.Cryptography.MD5]::Create()
        try {
            $idBytes = $md5.ComputeHash([System.Text.Encoding]::UTF8.GetBytes("$($Model.InvoiceNumber)|$isoDate|$($FacturXXmlBytes.Length)"))
            $idHex = ([System.BitConverter]::ToString($idBytes)).Replace('-', '')
        } finally {
            $md5.Dispose()
        }

        & $writeStr "trailer`n<< /Size 18 /Root 1 0 R /Info 17 0 R /ID [ <$idHex> <$idHex> ] >>`n"
        & $writeStr "startxref`n$xrefPos`n%%EOF`n"

        $outDir = [System.IO.Path]::GetDirectoryName($OutputPath)
        if (-not [string]::IsNullOrEmpty($outDir) -and -not [System.IO.Directory]::Exists($outDir)) {
            [void][System.IO.Directory]::CreateDirectory($outDir)
        }
        [System.IO.File]::WriteAllBytes($OutputPath, $ms.ToArray())
    } finally {
        $ms.Dispose()
    }
}
