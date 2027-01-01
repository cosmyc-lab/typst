// What a package that rebuilds the document leaves of the source: every
// element is written at the same place, that package's call.
#set document(title: "Rebuilt floats", author: "CND")
#set page(width: 12cm, height: 12cm)
#let rebuilt(it) = {
  if it.has("children") {
    it.children.map(rebuilt).join()
  } else if it.func() == heading or it.func() == figure {
    let fields = it.fields()
    let body = fields.remove("body")
    (it.func())(..fields, body)
  } else {
    it
  }
}
#show: columns.with(2)
#show figure: set figure(placement: top)
#rebuilt[
  = Title
  Words.

  == Section
  #figure(table(columns: 1, [cell]), caption: [First])
  #figure(rect[shape], caption: [Second])
  Last words.
]
