// Programs set as packages set them: a line in each row, moved to the right
// by an empty column, a padding or a table of its own.
#set document(title: "Programs", author: "typst-cnd")
#let program(columns, ..rows) = grid(columns: columns, column-gutter: 6pt, row-gutter: 5pt, ..rows)

#program(3, 
  [1:], grid.cell(colspan: 2)[*while* a crate is open *do*],
  [2:], [], [fill it],
  [3:], [], [close it],
  [4:], grid.cell(colspan: 2)[ring the bell],
)

#figure(kind: "algorithm", supplement: [Algorithm], caption: [Bare], table(
  columns: 1, stroke: none, align: left,
  [for each tray], pad(left: 12pt)[knead], pad(left: 12pt)[if the oven is cold],
  pad(left: 24pt)[light it], pad(left: 12pt)[bake], [serve],
))

// None of these is a program.
#table(columns: 2, [1], [Ada], [2], [Grace], [3], [Alan])
#table(columns: 2, [Revenue], [90], pad(left: 12pt)[Bread], [60], pad(left: 12pt)[Cakes], [30])
#grid(columns: 1, align: center, [A long title], [by], [Somebody])
#grid(columns: 2, align: left,
  [Author:], [Ada Lovelace], [], [A number], [], [A school], [Mail:], [ada\@example.org])
#grid(columns: 2, [*Wounds*], [], [], [⬜], [*Stress*], [], [], [⬜], [], [⬜])
#grid(columns: 2, [2014], [Studies], [2015], [First post], [2016], [Second post])
