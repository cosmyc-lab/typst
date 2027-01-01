/// What the real package does with the functions an author gives: enough for
/// the adapter that stands around `tablex`. The real one also calls them only once
/// the table is laid out.
#let tablex(..cells, columns: 1, map-cells: none, map-cols: none, map-drawn: none) = context {
  let cells = cells.pos().enumerate().map(((i, content)) => {
    let cell = (x: calc.rem(i, columns), y: calc.quo(i, columns), colspan: 1, rowspan: 1, content: content)
    if map-cells == none { cell } else { map-cells(cell) }
  })
  if map-cols != none {
    cells = range(columns).map(x => map-cols(x, cells.filter(cell => cell.x == x))).flatten()
  }
  // As a later version may have it, past what the adapter knows.
  if map-drawn != none { cells = map-drawn(cells) }
  grid(columns: columns, ..cells.sorted(key: cell => (cell.y, cell.x)).map(cell => cell.content))
}
#let gridx = tablex
