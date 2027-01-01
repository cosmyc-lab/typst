#set document(title: "Caption notes", author: "CND")
// A template numbers its figures by chapter, in a context block, and prints
// the source of a figure under its caption.
#set figure(numbering: (..n) => context [A.#n.pos().last()])
#show figure.caption: it => { align(center, it); context align(center, "Taken from " + "Smith" + " (2024)") }
#figure(rect[A], caption: [Yearly stock]) <stock>
#show figure.caption: it => { it.body; [ (own work)] }
#figure(rect[B], caption: [Yearly sales]) <sales>
// Marks and numbers around a caption are the template's, not its words.
#show figure.caption: it => { [-- ] + it.body + [ (1) --] }
#figure(rect[C], caption: [Yearly costs]) <costs>
// The supplement and the number, each in a cell.
#show figure.caption: it => grid(columns: 3, it.supplement, context it.counter.display(it.numbering), it.body)
#figure(rect[D], supplement: [Tabla], caption: [Yearly gains]) <gains>
// The number, in a block of its own above the title.
#set heading(numbering: "1.")
#show heading: it => { block[Chapter #context counter(heading).display("1")]; block(it.body) }
= Results
All is well.
// Or in one box with the title.
#show heading: it => box(width: 100%)[
  #align(right)[#counter(heading).display("1")]
  #align(right)[#it.body]
]
= A *sound* end
