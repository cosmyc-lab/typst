// tablex: it lays a table out by itself, each cell placed in a row of a
// one-column grid. Marks around the table and around the content of each
// cell say which cell is which. They take no room.
#let mark(name, value) = [#metadata(value)#label(name)]

#let table(original, defaults, scope, ..args) = {
  let own = args.named().at("map-cols", default: none)
  let marked(cell) = {
    if type(cell) != dictionary or "content" not in cell { return cell }
    let (x, y, colspan, rowspan, content) = cell
    cell.content = {
      mark("cnd-cell", (x: x, y: y, colspan: colspan, rowspan: rowspan))
      [#content]
      mark("cnd-cell", "end")
    }
    cell
  }
  // The columns are the last thing the package maps: every function of the
  // author has read its cells by then, and the cells are where they stay.
  let map(col, cells) = {
    let cells = if type(own) == function { own(col, cells) } else { cells }
    if type(cells) == array { cells.map(marked) } else { cells }
  }
  // One header row is the default, for lines and page breaks: only an author
  // who asks for it says that there is a header.
  let given = defaults + args.named()
  let is-said = "header-rows" in args.named() or given.at("repeat-header", default: false) != false
  let rows = given.at("header-rows", default: 1)
  mark("cnd-table", (header: if is-said and type(rows) == int { rows } else { 0 }))
  original(..args, map-cols: map)
  mark("cnd-table", "end")
}

// The same without lines, to arrange what is not a table.
#let grid(original, defaults, scope, ..args) = {
  mark("cnd-table", "grid")
  original(..args)
  mark("cnd-table", "end")
}
