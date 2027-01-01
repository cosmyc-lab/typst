#set document(title: "Words made by code", author: "CND")
// A logo built from boxes, inside blocks that run at layout.
#let TeX = context box({
  "T"
  box(move(dy: 2pt, "E"))
  "X"
})
#let LaTeX = context box({
  "L"
  h(-0.3em)
  box(move(dy: -2pt, text(size: 0.7em, "A")))
  h(-0.1em)
  TeX
})

A #TeX file, then a #LaTeX file, and #TeX again.

#LaTeX and #LaTeX.

// A title printed in the line of its text, after a block.
#show heading: it => context {
  block(height: 0pt, spacing: 0pt)[]
  text(weight: "bold", it.body)
  h(1em)
}

= #LaTeX files
#LaTeX and #TeX files.
