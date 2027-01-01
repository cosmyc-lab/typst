// A show rule that makes each figure and equation again to number it by
// section, under a label of its own.
#set document(title: "Made again", author: "A. Author")
#set heading(numbering: "1.")
#set math.equation(numbering: "(1)")

#let by-section(pattern) = n => context numbering(
  pattern,
  ..counter(heading).get(),
  n,
)

#show figure.where(kind: image): it => [#figure(
    it.body,
    caption: it.caption,
    kind: "again",
    supplement: it.supplement,
    numbering: by-section("1.1"),
  ) #label("fig:" + str(it.label))]
#show math.equation.where(block: true): it => {
  if it.has("label") and str(it.label).starts-with("eqt:") { return it }
  let name = if it.has("label") { str(it.label) } else { "none" }
  let again = [#math.equation(
      it.body,
      block: true,
      numbering: by-section("(1.1)"),
    ) #label("eqt:" + name)]
  // What lays it out is no node.
  if name == "last" { grid(columns: (1fr, auto), again, []) } else { again }
}

= One <one>

#figure(rect[Body], caption: [Named], alt: "A frame") <plot>

$ a = b $ <first>

$ c = d $

$ e = f $

- In an item: $ g = h $ <last>

See @fig:plot, #link(<plot>)[the plot], @eqt:first and @eqt:last.

// This rule prints more than the figure it makes again.
#show figure.where(kind: "note"): it => {
  figure(it.body, caption: it.caption, kind: "inner", supplement: [Note])
  [Added after.]
}
#figure([Held], caption: [Kept], kind: "note", supplement: [Note]) <note>

// This one prints the formula in two parts: it stays one equation.
#show math.equation.where(block: true): it => {
  if it.has("label") and str(it.label) == "parts" {
    grid(
      columns: 2,
      math.equation($ p = $, block: true, numbering: "(A)"),
      math.equation($ q $, block: true, numbering: "(A)"),
    )
  } else if it.has("label") and str(it.label) == "hidden" {
    hide(place(math.equation(it.body, block: true, numbering: "(A)")))
    it
  } else { it }
}
$ p = q $ <parts>

// Made again only to be measured.
$ r = s $ <hidden>

// A number read in a `context` block is the one the page shows.
#set heading(numbering: (..n) => context numbering("A.1", ..n))
= Two
#set heading(numbering: (..n) => [Appendix ] + context numbering("A", ..n))
= #none
