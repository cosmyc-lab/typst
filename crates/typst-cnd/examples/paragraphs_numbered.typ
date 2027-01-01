// A rule that makes each paragraph again with its number before it. The one
// it numbers is not a second paragraph, and a rule that looks into the body
// for its own mark finds it.
#set document(title: "Numbered paragraphs", author: "typst-cnd")
#let count = counter("par")
#let step = count.step()
#let number = context count.display()
#show par: it => {
  if it.body.at("children", default: ()).at(0, default: none) == step { return it }
  par(step + [§#number ] + it.body)
}

#set heading(numbering: "1.")
= Terms <terms>

The lender keeps the original.

The borrower returns it, see @terms.

#par[Both sign.]
