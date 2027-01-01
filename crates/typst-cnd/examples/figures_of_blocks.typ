// Figures whose bodies are texts: their frames and grids tie nothing together.
#set document(title: "Figures of blocks", author: "typst-cnd")
#set page(width: 12cm, height: 5cm, margin: 1cm)

#figure(kind: "theorem", supplement: [Theorem], block[
  #grid(
    columns: 2, gutter: 0pt,
    table(columns: 2, gutter: 0pt, [Every buyer takes one paper sheet home], [Terms

      water money light paper sound north table words green white small early water money]),
    [], [], [Both sides sign],
  )
])

#figure(kind: "callout", supplement: [Callout], block(stroke: 1pt, inset: 4pt)[
  #rect(width: 100%)[This is a callout]
  Callouts can be used to highlight very important information or notes.
])
