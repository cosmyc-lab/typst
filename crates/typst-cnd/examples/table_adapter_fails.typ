#set document(title: "Tables", author: "Jane Doe")
#import "@local/tablex:0.0.1": tablex

// The author reads what they wrote in a cell, and finds the marks of the
// adapter around it.
#let total(col, cells) = {
  let sum = cells.map(cell => int(cell.content.text)).sum()
  cells + ((x: col, y: 9, content: [#sum]),)
}

#tablex(columns: 2, map-cols: total, [1], [20], [3], [40])
