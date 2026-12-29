#let data = json("data.json")
#let layout-data = data.layout
#let mm(value) = float(value) * 1mm

#let size = float(layout-data.font_size) * 1pt
#let accent = rgb(layout-data.accent)
#let margin-left = mm(layout-data.margin_left)
#let margin-right = mm(layout-data.margin_right)
#let margin-top = mm(layout-data.margin_top)
#let margin-bottom = mm(layout-data.margin_bottom)
#let content-width = 210mm - margin-left - margin-right

// DIN 5008 geometry, locked and independent of the preset margins.
#let window = (x: 20mm, y: layout-data.window_top * 1mm, width: 85mm, height: 45mm)
#let note-zone = 17.7mm
#let info-x = 125mm
#let info-y = window.y + 5mm
#let body-y = window.y + window.height + 8.46mm
#let folds = if layout-data.form == "A" { (87mm, 192mm) } else { (105mm, 210mm) }
#let punch = 148.5mm

#let stack-lines(items) = items.map(item => text(item)).join(linebreak())
#let at-page(x, y, body) = place(top + left, dx: x - margin-left, dy: y - margin-top, body)

#let footer = {
  set text(size: 7pt, fill: luma(70))
  set par(leading: 0.45em)
  line(length: 100%, stroke: 0.5pt + accent)
  v(2mm, weak: true)
  if layout-data.footer_text != none {
    text(layout-data.footer_text)
    v(2mm, weak: true)
  }
  grid(
    columns: (auto,) * data.footer.len(),
    column-gutter: 1fr,
    ..data.footer.map(stack-lines),
  )
  v(2mm, weak: true)
  align(right, context [Seite #counter(page).display() von #counter(page).final().first()])
}

#let recipient-zone = {
  set par(leading: 0.4em)
  stack-lines(data.recipient)
}

#let info-block = {
  set par(leading: 0.4em)
  set text(size: calc.min(size, 9pt))
  grid(
    columns: (auto, 1fr),
    column-gutter: 3mm,
    row-gutter: 1.6mm,
    ..data.info.map(((label, value)) => (text(fill: luma(90), label), align(right, text(value)))).flatten(),
  )
}

#let letterhead = {
  set par(leading: 0.45em)
  grid(
    columns: (1fr, auto),
    column-gutter: 6mm,
    {
      text(size: 14pt, weight: "bold", fill: accent, data.seller_name)
      if data.seller_subtitle != none { linebreak(); text(size: 9pt, data.seller_subtitle) }
      if layout-data.header_text != none { linebreak(); text(size: 9pt, layout-data.header_text) }
    },
    if layout-data.logo != none {
      context {
        let logo(..size) = image(layout-data.logo, alt: "Logo", ..size)
        let by-height = logo(height: mm(layout-data.logo_max_height))
        if measure(by-height).width <= 60mm { by-height } else { logo(width: 60mm) }
      }
    },
  )
}

// Content that would leave its DIN zone fails loudly instead of being clipped or misprinted.
#let assert-fits(what, body, width, height) = {
  assert(
    measure(block(width: width, body)).height <= height,
    message: what + " passt nicht in den vorgesehenen DIN-5008-Bereich",
  )
}
#let assert-words-fit(what, strings, width) = {
  for word in strings.map(s => s.split()).flatten() {
    assert(
      measure(text(word)).width <= width,
      message: what + " enthält ein zu langes Wort: " + word,
    )
  }
}

#let din-overlay = {
  let guide = 0.6pt + rgb(220, 30, 30, 170)
  let zone(x, y, width, height, label) = place(top + left, dx: x, dy: y, rect(
    width: width,
    height: height,
    stroke: guide,
    fill: rgb(220, 30, 30, 18),
    inset: 1mm,
    align(bottom + right, text(size: 6pt, fill: rgb(220, 30, 30), label)),
  ))
  context if counter(page).get().first() == 1 {
    zone(window.x, window.y, window.width, window.height, "Anschriftfeld 85 × 45 mm")
    zone(info-x, info-y, 75mm, 40mm, "Informationsblock")
    for y in folds + (punch,) {
      place(top + left, dy: y, line(length: 210mm, stroke: (paint: guide.paint, thickness: 0.4pt, dash: "dashed")))
    }
  }
}

#set document(title: data.title, author: data.seller_name)
#set text(font: (layout-data.font, "Liberation Sans"), size: size, lang: "de", region: "DE", hyphenate: true)
#set par(leading: 0.55em)

#if data.attachment != none {
  pdf.attach(
    data.attachment,
    relationship: "alternative",
    mime-type: "text/xml",
    description: "Rechnungsdaten (EN 16931 CII XML)",
  )
}

#context {
  let footer-height = measure(block(width: content-width, footer)).height
  set page(
    paper: "a4",
    margin: (
      left: margin-left,
      right: margin-right,
      top: margin-top,
      bottom: margin-bottom + footer-height + 5mm,
    ),
    footer-descent: 5mm,
    footer: block(height: footer-height, footer),
    foreground: if layout-data.overlay { din-overlay },
  )

  let window-inner = window.width - 5mm
  let head-top = 5mm
  let head-width = 210mm - margin-left - margin-right
  let head-height = window.y - head-top - 2mm
  let info-width = calc.min(75mm, 210mm - info-x - margin-right)
  assert-fits("Briefkopf", letterhead, head-width, head-height)
  assert-fits("Empfängeranschrift", recipient-zone, window-inner, window.height - note-zone)
  assert-words-fit("Empfängeranschrift", data.recipient, window-inner)

  at-page(margin-left, head-top, block(width: head-width, height: head-height, letterhead))

  let return-line = text(size: 6.5pt, fill: luma(90), underline(offset: 1.5pt, data.return_address))
  assert-fits("Rücksendeangabe", return-line, window-inner, note-zone - 2mm)
  at-page(window.x + 5mm, window.y, block(
    width: window-inner,
    height: note-zone - 1.5mm,
    align(bottom, return-line),
  ))
  at-page(window.x + 5mm, window.y + note-zone, block(width: window-inner, recipient-zone))
  at-page(info-x, info-y, block(width: info-width, info-block))

  if layout-data.fold_marks {
    for y in folds { at-page(5mm, y, line(length: 4mm, stroke: 0.4pt + luma(120))) }
    at-page(5mm, punch, line(length: 6mm, stroke: 0.4pt + luma(120)))
  }

  let info-end = info-y + measure(block(width: info-width, info-block)).height + 8mm
  block(height: calc.max(body-y, info-end) - margin-top, above: 0pt, below: 0pt)

  text(size: size * 1.4, weight: "bold", fill: accent, data.title)
  v(4mm, weak: true)

  let cols = layout-data.columns.map(pct => pct * 1fr)
  table(
    columns: (auto, cols.at(0), cols.at(1), cols.at(2), auto, cols.at(3)),
    align: (right, left, right, right, right, right),
    inset: (x: 1.6mm, y: 1.8mm),
    stroke: (x, y) => if y > 0 { (bottom: 0.4pt + luma(200)) },
    fill: (x, y) => if y == 0 { accent },
    table.header(repeat: true, ..(
      "Pos.", "Bezeichnung", "Menge", "Einzelpreis", "USt.", "Gesamt",
    ).map(label => text(weight: "bold", fill: white, label))),
    ..data.lines.map(item => (
      text(item.id),
      {
        text(item.name)
        for detail in item.details {
          linebreak()
          text(size: size * 0.85, fill: luma(90), detail)
        }
      },
      text(item.quantity),
      {
        text(item.unit_price)
        if item.price_basis != none {
          linebreak()
          text(size: size * 0.85, fill: luma(90), item.price_basis)
        }
      },
      text(item.vat),
      text(item.total),
    )).flatten(),
  )

  let total-row(label, value) = (
    table.hline(stroke: 0.8pt + accent),
    strong(text(label)),
    strong(text(value)),
  )
  block(breakable: false, width: 100%, align(right, table(
    columns: (auto, auto),
    align: (left, right),
    column-gutter: 6mm,
    inset: (x: 1.6mm, y: 1.2mm),
    stroke: none,
    ..data.sums.flatten().map(cell => text(cell)),
    ..total-row("Gesamtbetrag", data.grand_total),
    ..if data.prepaid != none {
      let (paid, due) = data.prepaid
      (text(paid.at(0)), text(paid.at(1)), ..total-row(..due))
    },
  )))

  for paragraph in data.exemptions + data.payment + data.notes {
    block(above: 3.5mm, below: 0pt, text(paragraph))
  }
}
