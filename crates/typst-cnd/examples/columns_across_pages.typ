// Two columns that go on, side by side, on the next page: what one leaves
// open there — a table, a list — is not open in the other.
#set document(title: "Columns across pages", author: "typst-cnd")
#set page(width: 6cm, height: 3cm, margin: 5mm)

#grid(columns: 2, column-gutter: 5mm,
  table(columns: 2, [A1], [B1], [A2 #v(8mm)], [B2], [A3], [B3]),
  [Beside the table.],
  [Under the table.], [Last.])

#pagebreak()
#grid(columns: 2, column-gutter: 5mm,
  list[a1][a2 #v(8mm)][a3][a4],
  list[b1][b2 #v(8mm)][b3][b4])
