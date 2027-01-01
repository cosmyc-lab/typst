#set document(title: "Written paragraphs", author: "CND")
#set heading(numbering: "1")
// A paragraph written with `par` holds what it prints, as any other.
#let word(key) = context { if text.lang == "en" [Keywords] else [Mots] }
#par(first-line-indent: 0pt)[*#word("k"):* one, two.]

= Method <method>
#par[See @method.]

// A sentence that opens with a reference is its own, though the first words
// printed were written in the figure.
#show ref: it => {
  let target = it.element
  if target != none and target.func() == figure {
    link(it.target, [#target.supplement#h(0.25em)#numbering("A-1", 1, 1)])
  } else { it }
}
@stock lists the crates.
#figure(supplement: [Tab], table(columns: 2, [apples], [40]), caption: [Stock]) <stock>
