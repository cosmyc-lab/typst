// An exam prints its school and the lines to fill in a boxed grid of the first
// page's header, and nowhere else.
#set document(title: "Boxed header", author: "typst-cnd")
#set page(height: 8cm, header: context if here().page() == 1 [
  #box(width: 100%, grid(
    columns: 2,
    [School of the harbour],
    [#context "Surname": #box(width: 1fr, repeat[.])],
  ))
])

First question.
#pagebreak()
Second question.
