// Ledger prelude (P4-S1): fonts, heading sizes and the table helper that every
// generated document uses. Values arrive already formatted by Rust.
#set text(font: "Libertinus Serif", size: 11pt)
#set par(justify: false)
#show heading: set text(size: 11.5pt)
#show heading.where(level: 1): set text(size: 16pt)
#show heading.where(level: 2): set text(size: 13pt)
#set table.cell(breakable: false)

#let ledger-ink = luma(0)
#let ledger-faint = luma(140)
#let ledger-error = rgb(190, 30, 30)
#let ledger-ok = rgb(20, 130, 60)
// A template's prompt in an empty paragraph (P9-S9).
#let ledger-prompt(t) = text(fill: ledger-faint, style: "italic", t)
// Markdown text layer (P10-S3, D9): marks in transparent text, so text taken
// from the PDF reads as Markdown. Artifacts: screen readers and the tag tree
// skip them. They take no width: `o` ends where it stands, `c` starts there.
// Smaller and narrowed so they overlap the words around them as little as
// possible; at other sizes pdftotext puts some on a line of their own (8pt
// read every table of the sample cleanly; 6pt and full size did not).
#let ledger-md-text(t) = text(size: 8pt, fill: rgb(0, 0, 0, 0), t)
#let ledger-md-o(t) = context pdf.artifact(box(width: 0pt, place(bottom + right, scale(x: 40%, origin: right, ledger-md-text(t)))))
#let ledger-md-c(t) = pdf.artifact(box(width: 0pt, place(bottom + left, scale(x: 40%, origin: left, ledger-md-text(t)))))
// The `|---|` line under a table's header, in the gap between the rows.
#let ledger-md-rule(n, dy) = pdf.artifact(place(bottom + left, dy: dy, box(width: 100cm, text(fill: rgb(0, 0, 0, 0), "|" + "---|" * n))))
// A bullet as a shape, so only the mark's "-" is text.
#let ledger-md-bullet = [#pdf.artifact(box(baseline: -0.25em, circle(radius: 1.3pt, fill: black)))#h(1fr)#ledger-md-o("- ")]

#let ledger-line = 0.5pt + luma(150)
#let ledger-heavy = 0.9pt + luma(90)

// Column widths that fill `width`, as the editor's col_width::column_widths:
// `auto` columns follow their natural width, weighted columns share the rest,
// keeping at least a fair minimum each.
#let ledger-widths(weights, natural, width) = {
  let n = weights.len()
  let nat(i) = calc.max(natural.at(i), 1pt)
  let w(i) = calc.max(weights.at(i), 1)
  let autos = range(n).filter(i => weights.at(i) == auto)
  if autos.len() == n {
    let sum = range(n).map(nat).sum()
    return range(n).map(i => width * (nat(i) / sum))
  }
  let sum-w = range(n).filter(i => weights.at(i) != auto).map(w).sum()
  if autos.len() == 0 {
    return range(n).map(i => width * w(i) / sum-w)
  }
  let need = (n - autos.len()) * width / (n * 2)
  let a = autos.map(nat).sum()
  let (scale, rest) = if width - a >= need { (1, width - a) } else { ((width - need) / a, need) }
  range(n).map(i => if weights.at(i) == auto { nat(i) * scale } else { rest * w(i) / sum-w })
}

// A table that fills the text width. `rows` holds every display row; a cell is
// (text, align) with align "l", "c" or "r", optionally (text, align, span) for
// a merged header cell, (text, align, 1, true) for an error value, a failing
// check or a total that does not foot, and (text, align, 1, "ok") for a check
// cell that is zero (P9-S8). Cells
// covered by a merge are `none`. `widths`: `auto` (fit to content) or a weight
// per column. Content-fitted tables shrink their font, down to 7pt, to fit.
#let ledger-table(
  rows,
  widths: (),
  header: 0,
  size: 10pt,
  borders: "grid",
  shading: "header",
  unit: none,
  total-row: false,
  total-col: false,
  key: none,
  row-ids: (),
  col-ids: (),
  md: false,
) = layout(avail => {
  let n = widths.len()
  let nrows = rows.len()
  let span(c) = c.at(2, default: 1)
  let natural(fs) = range(n).map(i => {
    let ws = rows
      .map(r => r.at(i))
      .filter(c => c != none and span(c) == 1)
      .map(c => {
        let was = c.at(6, default: (none,)).at(0)
        measure(text(size: fs, if was == none { c.at(0) } else { was + " " + c.at(0) })).width
      })
    calc.max(2 * fs, ..ws) + 1.5 * fs
  })
  let fs = size
  if widths.all(w => w == auto) {
    let total = natural(fs).sum(default: 0pt)
    if total > avail.width {
      fs = calc.max(calc.min(7pt, size), fs * (avail.width / total))
    }
  }
  let cols = ledger-widths(widths, natural(fs), avail.width)
  let aligns = (l: left, c: center, r: right)
  // Cells align to the top, so a row with a wrapped cell still has all its
  // other cells on the row's first text line.
  // A right-aligned cell is a number: it never wraps, so text extraction keeps
  // it whole (P10-S1). Other cells may wrap.
  //
  // The first cell of each row carries two invisible marks (P8-S6) at the
  // top left and bottom left of its text area, so the editor can find the
  // row on the page (repeated header rows too) and, with the column widths
  // and insets, every cell's box.
  let (ix, iy) = (0.75 * fs, 0.35 * fs)
  let marks(y) = if key != none and y < row-ids.len() {
    let r = row-ids.at(y)
    place(top + left, metadata((ledger: "row", b: key, r: r, cols: cols.map(w => w / 1pt), ids: col-ids, ix: ix / 1pt, iy: iy / 1pt)))
    place(bottom + left, metadata((ledger: "row-end", b: key, r: r)))
  }
  // A cell's own fill and lines (P9-S12) come as `c.at(4)`, the second line
  // of a double top or bottom edge as `c.at(5)`, drawn 2pt inside the edge.
  let mk(c, bold, x, y) = table.cell(
    colspan: span(c),
    align: aligns.at(c.at(1)) + top,
    ..c.at(4, default: (:)),
    {
      if x == 0 { marks(y) }
      if md and x == 0 and y == header - 1 { ledger-md-rule(n, 0.65em) }
      for (side, s) in c.at(5, default: (:)) {
        let dy = if side == "top" { -iy + 2pt } else { iy - 2pt }
        place(if side == "top" { top + left } else { bottom + left }, dx: -ix, dy: dy, line(length: 100% + 2 * ix, stroke: s))
      }
      let flag = c.at(3, default: false)
      let body = if flag == true { text(fill: ledger-error, c.at(0)) } else if flag == "ok" { text(fill: ledger-ok, c.at(0)) } else if type(flag) == str { text(fill: rgb(flag), c.at(0)) } else { c.at(0) }
      // A tracked change (P18-S3): underlined, after the old value struck through.
      let body = body
      let change = c.at(6, default: none)
      if change != none {
        let (was, color) = change
        body = text(fill: rgb(color), underline(body))
        if was != none { body = text(fill: rgb(color), strike(was)) + h(0.3em) + body }
      }
      let body = if c.at(1) == "r" { box(body) } else { body }
      // The hidden letter gives an empty cell a text line for its mark to sit on.
      if md { ledger-md-o("| "); box(width: 0pt, hide[x]) }
      if bold { strong(body) } else { body }
      if md and x + span(c) == n { ledger-md-c(" |") }
    },
  )
  // A cell is bold in a totals row or column (the last one).
  let cells(r, y) = {
    let last = r.len() - 1
    r.enumerate().filter(((i, c)) => c != none).map(((i, c)) => mk(c, (total-row and y == nrows - 1) or (total-col and i == last), i, y))
  }
  let heavy = header > 0 and header < nrows and borders != "none"
  let hn = calc.min(header, nrows)
  let head = rows.slice(0, hn).enumerate().map(((y, r)) => cells(r, y)).flatten()
  let body = rows.slice(hn).enumerate().map(((y, r)) => cells(r, y + hn)).flatten()
  let stroke = if borders == "grid" { ledger-line } else if borders == "rows" { (x, y) => (y: ledger-line) } else { none }
  let frame = if borders == "outline" {
    (
      table.vline(x: 0, stroke: ledger-line),
      table.vline(x: n, stroke: ledger-line),
      table.hline(y: 0, stroke: ledger-line),
      table.hline(y: nrows, stroke: ledger-line),
    )
  } else { () }
  let total-lines = (
    ..if total-row and nrows > 1 { (table.hline(y: nrows - 1, stroke: ledger-heavy),) } else { () },
    ..if total-col and n > 1 { (table.vline(x: n - 1, stroke: ledger-heavy),) } else { () },
  )
  let fill(x, y) = if (total-row and y == nrows - 1 and nrows > 1) or (total-col and x == n - 1 and n > 1) {
    luma(214)
  } else if shading != "none" and y < header { luma(232) } else if (
    shading == "banded" and y >= header and calc.rem(y - header, 2) == 1
  ) { luma(246) }
  if unit != none {
    align(right, text(size: 0.9 * fs, fill: ledger-faint, unit))
  }
  // No ligatures or hyphenation in cells, and a gap of 1.5 em between columns
  // (inset on both sides), so `pdftotext -layout` reads each row on one line
  // with its cells apart (P10-S1).
  text(size: fs, ligatures: false, hyphenate: false, table(
    columns: cols,
    inset: (x: ix, y: iy),
    stroke: stroke,
    fill: fill,
    ..if header > 0 {
      (table.header(repeat: true, ..head, ..if heavy { (table.hline(stroke: ledger-heavy),) } else { () }),)
    } else { () },
    ..body,
    ..frame,
    ..total-lines,
  ))
})

// A chart drawn by ledger-chart as SVG (P5-S1), scaled to the text width.
// Vector in the PDF. `alt` is the chart title.
#let ledger-chart(svg, alt, pct: 100%) = block(
  width: 100%,
  breakable: false,
  align(center, image(bytes(svg), format: "svg", width: pct, alt: alt)),
)

// A list item (P9-S2): the marker in a hanging column 7mm wide, the whole
// item indented 7mm per level. Items sit closer together than paragraphs.
#let ledger-li(level, marker, body) = block(above: 0.6em, below: 0.6em, pad(left: level * 7mm, grid(
  columns: (7mm, 1fr),
  marker,
  body,
)))

// A picture (P9-S3), `pct` of the width it is given.
#let ledger-image(path, alt, pct: 100%) = image(path, width: pct, alt: if alt == "" { none } else { alt })
#let ledger-missing(name) = block(width: 100%, height: 2cm, fill: luma(240), stroke: ledger-line, inset: 6pt)[
  #text(fill: ledger-faint, size: 9pt)[Picture missing: #name]
]

// Hyperlinks (P9-S11): blue and underlined unless the run has its own
// colour. A link to a heading only links when the heading is in this
// compile (a page window may leave it out).
#let ledger-link-blue = rgb("#1f4e9c")
#let ledger-link-look(body) = underline(text(fill: ledger-link-blue, body))
#let ledger-link(dest, body) = link(dest, ledger-link-look(body))
#let ledger-goto(dest, body) = context {
  if query(dest).len() > 0 { link(dest, ledger-link-look(body)) } else { ledger-link-look(body) }
}

// Shapes (P9-S11): `pct` of the text width; a box `h` high with its text in
// the middle, or a line or arrow with its text above.
#let ledger-shape(kind, pct, h, fill, stroke, body) = block(width: pct * 1%, breakable: false, layout(size => {
  let w = size.width
  let st = if stroke == none { none } else { 1pt + stroke }
  let ink = if stroke == none { black } else { stroke }
  let label = if body == "" { none } else { align(center, text(size: 10pt, body)) }
  let inside = align(center + horizon, text(size: 10pt, body))
  if kind == "line" {
    stack(spacing: 1.5mm, label, line(length: w, stroke: 1.2pt + ink))
  } else if kind == "arrow" {
    let head = 3mm
    stack(spacing: 1.5mm, label, box(width: w, height: head, {
      place(horizon + left, line(length: w - head, stroke: 1.2pt + ink))
      place(right, polygon(fill: ink, (0pt, 0pt), (head, head / 2), (0pt, head)))
    }))
  } else if kind == "callout" {
    let t = 5mm
    box(width: w, height: h + t, {
      place(curve(fill: fill, stroke: st,
        curve.move((0pt, 0pt)), curve.line((w, 0pt)), curve.line((w, h)),
        curve.line((14mm, h)), curve.line((6mm, h + t)), curve.line((8mm, h)),
        curve.line((0pt, h)), curve.close()))
      box(width: w, height: h, inset: 3mm, inside)
    })
  } else {
    block(width: w, height: h, fill: fill, stroke: st, radius: if kind == "rounded" { 3mm } else { 0pt }, inset: 3mm, inside)
  }
}))

// Captions and cross-references (P9-S4). A caption's label, before its text.
#let ledger-cap(label) = [#label: ]
// The page the block labelled `target` is on; `missing` (a literal, so the
// page view can find the reference) while it is not laid out.
#let ledger-pageref(target, missing) = context {
  let found = query(target)
  if found.len() > 0 { str(counter(page).at(found.first().location()).first()) } else { missing }
}

// A table of contents or list of tables or figures (P9-S5): one line per
// entry with dot leaders and the page, a link to the entry in the PDF.
#let ledger-toc-line(level, body, target) = context {
  let found = query(target)
  let page = if found.len() > 0 { str(counter(page).at(found.first().location()).first()) } else { "" }
  let line = block(above: 0.45em, below: 0.45em, pad(left: (level - 1) * 5mm, box(width: 100%)[#body #box(width: 1fr, repeat[.~]) #page]))
  if found.len() > 0 { link(found.first().location(), line) } else { line }
}
#let ledger-toc(title, entries) = block(width: 100%, above: 1em, below: 1.2em)[
  #block(below: 0.8em, text(weight: "bold", size: 1.15em, title))
  #for (level, body, target) in entries { ledger-toc-line(level, body, target) }
]

#set page(paper: "a4", flipped: false, margin: (top: 20mm, right: 20mm, bottom: 20mm, left: 20mm))
// Styles (P9-S1)
#set text(font: "Libertinus Serif", size: 11pt, weight: "regular", style: "normal", fill: rgb("#000000"))
#set par(spacing: 13.2pt, first-line-indent: 0mm)
#show <s-title>: set text(font: "Libertinus Serif", size: 22pt, weight: "regular", style: "normal", fill: rgb("#000000"))
#show <s-title>: set block(above: 0pt, below: 4pt, sticky: true)
#show <s-subtitle>: set text(font: "Libertinus Serif", size: 14pt, weight: "regular", style: "normal", fill: rgb("#595959"))
#show <s-subtitle>: set block(above: 0pt, below: 12pt, sticky: true)
#show heading.where(level: 1): set text(font: "Libertinus Serif", size: 16pt, weight: "bold", style: "normal", fill: rgb("#000000"))
#show heading.where(level: 1): set block(above: 20.6pt, below: 8.6pt, sticky: true)
#show heading.where(level: 2): set text(font: "Libertinus Serif", size: 13pt, weight: "bold", style: "normal", fill: rgb("#000000"))
#show heading.where(level: 2): set block(above: 15.6pt, below: 8.1pt, sticky: true)
#show heading.where(level: 3): set text(font: "Libertinus Serif", size: 11.5pt, weight: "bold", style: "normal", fill: rgb("#000000"))
#show heading.where(level: 3): set block(above: 16.6pt, below: 8.6pt, sticky: true)
#show <s-caption>: set text(font: "Libertinus Serif", size: 9.5pt, weight: "regular", style: "italic", fill: rgb("#000000"))
#show <s-caption>: set block(above: 3pt, below: 9pt, sticky: false)
#show <s-note>: set text(font: "Libertinus Serif", size: 9pt, weight: "regular", style: "normal", fill: rgb("#404040"))
#show <s-note>: set block(above: 0pt, below: 13.2pt, sticky: false)
#show <s-quote>: set text(font: "Libertinus Serif", size: 11pt, weight: "regular", style: "italic", fill: rgb("#000000"))
#show <s-quote>: set block(above: 0pt, below: 13.2pt, sticky: false, inset: (left: 10mm))
#show strong: it => text(weight: "bold")[#it.body]
#show emph: it => text(style: "italic")[#it.body]

#heading(level: 1)[#"Deposits"] <b1>

#ledger-table(
  widths: (2, auto, auto,),
  header: 1,
  size: 10pt,
  borders: "grid",
  shading: "header",
  key: 10,
  row-ids: (2, 3, 4, 5,),
  col-ids: (6, 7, 8,),
  (
    (("Branch", "c"), ("Balance", "c"), ("As of", "c"),),
    (("Dhaka", "l"), ("1,23,45,678.90", "r"), ("26-Nov-2026", "r"),),
    (("Sylhet", "l"), ("0.100", "r"), ("", "l"),),
    (("Total", "l"), ("1,23,45,679.00", "r"), ("TRUE", "r"),),
  ),
) <b10>

#par[#"Total deposits stand at "#"1,23,45,679.00"#text(weight: "bold")[#" taka."]] <b11>

#heading(level: 2)[#"Rates and maturity"] <b15>

#ledger-table(
  widths: (auto, auto, auto, auto, auto, auto,),
  header: 1,
  size: 10pt,
  borders: "rows",
  shading: "header",
  unit: "figures in million",
  key: 46,
  row-ids: (16, 17, 18, 19, 20, 21,),
  col-ids: (22, 23, 24, 25, 26, 27,),
  (
    (("Product", "c"), ("Balance", "c"), ("Share", "c"), ("Rate", "c"), ("Last month", "c"), ("Change", "c"),),
    (("Savings", "l"), ("4,52,310.25", "r"), ("41.2%", "r"), ("3.50%", "r"), ("3.50%", "r"), ("-", "r"),),
    (("Term deposit", "l"), ("5,10,420.80", "r"), ("46.5%", "r"), ("7.25%", "r"), ("7.00%", "r"), ("0.25%", "r"),),
    (("Current", "l"), ("1,05,230.10", "r"), ("9.6%", "r"), ("0.00%", "r"), ("0.00%", "r"), ("-", "r"),),
    (("Special notice", "l"), ("29,180.40", "r"), ("2.7%", "r"), ("4.50%", "r"), ("4.75%", "r"), ("(0.25%)", "r"),),
    (("Total", "l"), ("10,97,141.55", "r"), ("100.0%", "r"), ("", "l"), ("", "l"), ("", "l"),),
  ),
) <b46>

#ledger-table(
  widths: (auto, auto, auto, auto, auto, auto, auto, auto, auto,),
  header: 2,
  size: 10pt,
  borders: "grid",
  shading: "banded",
  unit: "figures in crore",
  key: 47,
  row-ids: (29, 30, 31, 32, 33, 34, 35,),
  col-ids: (36, 37, 38, 39, 40, 41, 42, 43, 44,),
  (
    (("Bucket", "c"), ("Outflow", "c", 4), none, none, none, ("Inflow", "c", 4), none, none, none,),
    (("", "l"), ("Deposits", "c"), ("Borrowing", "c"), ("Other", "c"), ("Total", "c"), ("Loans", "c"), ("Placements", "c"), ("Other", "c"), ("Total", "c"),),
    (("Up to 1 month", "l"), ("1,840.50", "r"), ("320.00", "r"), ("95.25", "r"), ("2,255.75", "r"), ("2,150.00", "r"), ("410.00", "r"), ("75.50", "r"), ("2,635.50", "r"),),
    (("1 to 3 months", "l"), ("960.00", "r"), ("150.75", "r"), ("40.00", "r"), ("1,150.75", "r"), ("1,320.25", "r"), ("260.00", "r"), ("-", "r"), ("1,580.25", "r"),),
    (("3 to 12 months", "l"), ("2,410.25", "r"), ("-", "r"), ("120.50", "r"), ("2,530.75", "r"), ("2,875.00", "r"), ("180.00", "r"), ("35.00", "r"), ("3,090.00", "r"),),
    (("1 to 5 years", "l"), ("1,530.00", "r"), ("410.00", "r"), ("-", "r"), ("1,940.00", "r"), ("3,360.50", "r"), ("-", "r"), ("15.25", "r"), ("3,375.75", "r"),),
    (("Over 5 years", "l"), ("620.75", "r"), ("-", "r"), ("-", "r"), ("620.75", "r"), ("1,890.00", "r"), ("-", "r"), ("-", "r"), ("1,890.00", "r"),),
  ),
) <b47>

#ledger-chart("<svg xmlns='http://www.w3.org/2000/svg' width='480pt' height='270pt' viewBox='0 0 480 270' font-family='Source Sans 3'><text x='240' y='21' font-size='13' text-anchor='middle' fill='#222222' font-weight='bold'>Deposits by branch</text><rect x='217.3' y='250' width='9' height='9' fill='#3b6ea8'/><text x='231.3' y='258' font-size='9' text-anchor='start' fill='#222222'>Balance</text><line x1='77' y1='230' x2='472' y2='230' stroke='#888888' stroke-width='0.6'/><text x='73' y='233' font-size='9' text-anchor='end' fill='#666666'>0.00</text><line x1='77' y1='191.4' x2='472' y2='191.4' stroke='#dddddd' stroke-width='0.6'/><text x='73' y='194.4' font-size='9' text-anchor='end' fill='#666666'>25,00,000.00</text><line x1='77' y1='152.8' x2='472' y2='152.8' stroke='#dddddd' stroke-width='0.6'/><text x='73' y='155.8' font-size='9' text-anchor='end' fill='#666666'>50,00,000.00</text><line x1='77' y1='114.2' x2='472' y2='114.2' stroke='#dddddd' stroke-width='0.6'/><text x='73' y='117.2' font-size='9' text-anchor='end' fill='#666666'>75,00,000.00</text><line x1='77' y1='75.6' x2='472' y2='75.6' stroke='#dddddd' stroke-width='0.6'/><text x='73' y='78.6' font-size='9' text-anchor='end' fill='#666666'>1,00,00,000.00</text><line x1='77' y1='37' x2='472' y2='37' stroke='#dddddd' stroke-width='0.6'/><text x='73' y='40' font-size='9' text-anchor='end' fill='#666666'>1,25,00,000.00</text><text x='175.8' y='242' font-size='9' text-anchor='middle' fill='#222222'>Dhaka</text><text x='373.3' y='242' font-size='9' text-anchor='middle' fill='#222222'>Sylhet</text><rect x='106.6' y='39.4' width='138.3' height='190.6' fill='#3b6ea8'/><text x='175.8' y='36.4' font-size='8' text-anchor='middle' fill='#222222'>1,23,45,678.90</text><rect x='304.1' y='230' width='138.3' height='0' fill='#3b6ea8'/><text x='373.3' y='227' font-size='8' text-anchor='middle' fill='#222222'>0.100</text></svg>", "Deposits by branch") <b13>

#metadata((ledger: "break", b: 14))#pagebreak()

#metadata(none) <ledger-end>
