// A template that boxes its tables and captions: a table is still a table, the
// text of its cells is in them, and each caption is said once.
#set document(title: "Tables boxed", author: "typst-cnd")
#set page(
  width: 12cm,
  height: 9cm,
  footer: table(columns: 2, [Left foot], [Right foot]),
)
#show table: it => align(center, box(it))
#show rect: it => box(it)
#show par: it => block(it.body)

#table(columns: 1, [The only cell])

#table(columns: 2,
  [Left cell],
  figure(rect[A drawing], caption: [What the drawing shows]),
)

#table(columns: 2,
  table(columns: 2, [Inner cell], figure(rect[Another], caption: [What it shows])),
)

#[
  #show figure.caption: it => [#it.supplement: #it.body]
  #figure(table(columns: 2, [One], [Two]), caption: [Two numbers])
]

#box[First tag] #box(align(center)[Second tag]) #box(align(center)[Third tag])

#figure(rect[A plan], placement: top, caption: [The plan of the house])

#pagebreak()
The last page.
