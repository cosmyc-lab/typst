// Lists, tables, headings and boxes that a template lays out its own way.
#set document(title: "Restyled blocks", author: "CND")
#set page(width: 16cm, height: auto)

= Lists
#[
  // The same list again, with other settings.
  #show enum.where(numbering: "1."): it => enum(numbering: "(i)", ..it.children)
  + One *bold*
  + Two
]
#[
  // Each item in a grid of its own, after a sign.
  #show list: it => stack(
    spacing: 6pt,
    ..it.children.map(item => grid(columns: (10pt, 1fr), sym.bullet, item.body)),
  )
  - Alpha
  - Beta
]
#[
  // Words of a paragraph.
  #show list: it => it.children.map(item => item.body).join([, ])
  - red
  - green
]
#[
  #show list: none
  - never shown
]

= Tables
#[
  #show table: it => if it.fill == yellow { it } else {
    table(columns: it.columns, fill: yellow, ..it.children)
  }
  #table(columns: 2, table.header[Name][Value], [a], [1])
]

= Boxes
#figure(box(stroke: 1pt, table(columns: 2, [boxed], [table])), caption: [Framed])

#box(width: 48%)[- left] #h(1fr) #box(width: 48%)[- right]

A word next to #box(grid(columns: 2, [a], [grid])) in a line.

// A slide: its title is drawn by the page's header.
#show heading: none
= Not shown here
The end.
