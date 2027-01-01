#set document(title: "Tables", author: "Jane Doe")
#import "@local/tablex:0.0.1": tablex

// The last cell of each column is the sum of those before it: the author
// reads what they wrote in the cells.
#let total(col, cells) = {
  let last = cells.last()
  last.content = [#cells.slice(0, -1).map(cell => int(cell.content.text)).sum()]
  (..cells.slice(0, -1), last)
}

#tablex(columns: 2, map-cols: total, [1], [20], [3], [40], [s], [s])
