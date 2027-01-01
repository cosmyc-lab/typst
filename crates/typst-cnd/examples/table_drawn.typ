#set document(title: "Tables", author: "Jane Doe")
#set page(height: 5cm)

// A table as a package lays it out by itself, with the marks its adapter
// puts around it and around the content of each cell.
#let mark(name, value) = [#metadata(value)#label(name)]
#let cell(x, y, body, colspan: 1, rowspan: 1) = block(width: 2cm, {
  mark("cnd-cell", (x: x, y: y, colspan: colspan, rowspan: rowspan))
  body
  mark("cnd-cell", "end")
})
#let drawn(rows, ..said) = {
  mark("cnd-table", if said.pos().len() > 0 { said.pos().first() } else { (header: 0) + said.named() })
  context grid(columns: 1, ..rows.map(row => stack(dir: ltr, ..row)))
  mark("cnd-table", "end")
}

#drawn(header: 1, (
  (cell(0, 0)[Name], cell(1, 0)[Age]),
  (cell(0, 1, rowspan: 2)[Bob], cell(1, 1)[40], cell(1, 2)[41]),
  // The header of the next page.
  (cell(0, 0)[Name], cell(1, 0)[Age]),
  (cell(1, 3)[], cell(0, 3)[Ana]),
))

#drawn((
  (cell(0, 0)[Outer], cell(1, 0, drawn(((cell(0, 0)[a], cell(1, 0)[b]),)))),
))

#mark("cnd-table", "grid")
#drawn(((cell(0, 0)[Left], cell(1, 0)[Right]),))
#mark("cnd-table", "end")
