// tablex: it lays a table out by itself, each cell placed in a row of a
// one-column grid. Marks around the table and around the content of each
// cell say which cell is which. They take no room.
#let mark(name, value) = [#metadata(value)#label(name)]

#let table(original, defaults, scope, ..args) = {
  let own = args.named().at("map-cells", default: none)
  let around(cell, content) = {
    let (x, y, colspan, rowspan) = cell
    mark("cnd-cell", (x: x, y: y, colspan: colspan, rowspan: rowspan))
    [#content]
    mark("cnd-cell", "end")
  }
  let is-cell(value) = type(value) == dictionary and "content" in value
  let map(cell) = {
    let cell = if own == none { cell } else { own(cell) }
    if not is-cell(cell) { return cell }
    let content = cell.content
    cell.content = if type(content) != function { around(cell, content) } else {
      (x, y) => {
        let found = content(x, y)
        if not is-cell(found) { return around(cell + (x: x, y: y), found) }
        found + (content: around(found, found.content))
      }
    }
    cell
  }
  // One header row is the default, for lines and page breaks: only an author
  // who asks for it says that there is a header.
  let given = defaults + args.named()
  let is-said = "header-rows" in args.named() or given.at("repeat-header", default: false) != false
  let rows = given.at("header-rows", default: 1)
  mark("cnd-table", (header: if is-said and type(rows) == int { rows } else { 0 }))
  original(..args, map-cells: map)
  mark("cnd-table", "end")
}

// The same without lines, to arrange what is not a table.
#let grid(original, defaults, scope, ..args) = {
  mark("cnd-table", "grid")
  original(..args)
  mark("cnd-table", "end")
}
