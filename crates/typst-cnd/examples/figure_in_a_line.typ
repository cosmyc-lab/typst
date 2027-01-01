// A box in a line of text that holds figures, lists and tables with notes and
// references of their own.
#set document(title: "Figure in a line", author: "A. Author")
#set heading(numbering: "1.")

= Start <start>

Words before #box[words in the box

  #figure(table(columns: 2)[Left][Right], caption: [Boxed table])

  words under it] and words after.

// A package that wraps text around a figure sets both in a grid.
Beside: #box(grid(columns: 2, figure(rect[Drawn], caption: [Wrapped figure]), [wrapping text])) end.

List #box[
- Item #footnote[First note] of @start
/ Term: Told #footnote[Second note] in @start] end.

// A rule lays a caption out in a box.
#[
  #show figure.caption: it => context box(align(left, it.body))
  #figure(rect[Shape], caption: [Restyled #footnote[Third note]])
]

// A rule draws the only line of a code beside its number.
#[
  #show raw.line: it => box(width: 100%, grid(columns: 2, [#it.number], par(it.body)))
  #figure(raw("one = f(1)", lang: "py"), caption: [Listing], kind: "listing", supplement: [Code])
]

// What the line reads as a whole keeps the figure in it.
Moved #box[here #move(dx: 2pt, figure(rect[Inside], caption: [Kept])) and] there.

#[
  #show raw.where(block: true): it => for line in it.text.split("\n") { par(raw(line)) }
  ```py
  alpha = one
  beta = two
  gamma = three
  delta = four
  ```
]
