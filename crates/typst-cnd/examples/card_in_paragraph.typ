// A card is a box as wide as the page: written right after a line of text, it
// is a part of that paragraph, blocks included.
#set document(title: "Card in a paragraph", author: "A. Author")
#set list(marker: [--])
#set terms(separator: [ -- ])
#let card(title, body) = box(fill: aqua, width: 100%, radius: 4pt)[
  #set text(9pt)
  #pad(10pt)[*#title* \ #body]
]

Text before the list card.
#card("Try this")[
  - Alpha step
  - Beta step
]
Text after the list card.

Text before the code card.
#card("Read this")[
  Some words.

  ```python
  age = 20
  ```

  / Term: Its description
]
Text after the code card.

Text before the table card.
#card("Compare")[#table(columns: 2)[Left cell][Right cell]]

// A package sets text beside a figure: a `context` gives the words of a cell.
#box(grid(
  columns: 2,
  figure(rect(), caption: [The shape]),
  context [Words beside it,],
)) then words below it.

// A cover spreads the characters of a label over a width.
Name of the author: #box(width: 3cm, stack(dir: ltr, spacing: 1fr, [作], [者]))
