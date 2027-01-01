#set document(title: "Restyled captions", author: "CND")
// A package hands a theorem's statement to its show rule through a metadata
// in the caption, after the title: both are what the caption prints.
#show figure.caption: it => {
  let (title, statement) = it.body.children.first().value
  block[*Theorem #context it.counter.display(it.numbering)* (#title). #statement]
}
#let theorem(title, statement) = figure(
  kind: "theorem", supplement: "Theorem",
  caption: metadata((title, statement)) + "" + title, none,
)
#theorem[Bound][Stock never exceeds *forty* crates.] <bound>
By @bound, one shelf is enough.
