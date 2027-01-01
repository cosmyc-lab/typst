// A row that breaks across pages keeps, in each cell, the figure that floats
// from it and the theorem drawn on both pages.
#set document(title: "Floats across pages", author: "typst-cnd")
#set page(width: 12cm, height: 5cm, margin: 1cm)
#set text(10pt)

#table(
  columns: 2,
  [
    Left one two three four five six seven eight nine ten eleven twelve.

    #figure(rect[Plan of the hall], placement: bottom, caption: [The hall])

    Left again one two three four five six seven eight nine ten eleven.
  ],
  [
    #figure(kind: "theorem", supplement: [Theorem], block[
      Right one two three four five six seven eight nine ten eleven twelve.

      Right again one two three four five six seven eight nine ten eleven.
    ])
  ],
)
