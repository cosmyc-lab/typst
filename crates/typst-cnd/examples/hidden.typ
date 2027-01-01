// What `hide` keeps off the page: the room a text takes, never its words.
#set document(title: "Hidden content", author: "Ana Costa")
#set page(
  width: 16cm, height: 9cm, margin: (top: 2cm),
  header: context {
    let titles = query(heading).filter(it => it.location().page() == here().page())
    if titles != () { titles.last() }
  },
)
// A theme for slides prints the title in the header, and hides it here.
#show heading: it => if it.level == 1 { it } else { it.body }
#let slide(title) = {
  pagebreak(weak: true)
  { show heading: none; [== #title] }
}

= Report

The first draft leaves 0.#hide[a]5 line above.

#hide[A whole sentence nobody reads.]

#hide[
  - covered point
  / Covered: term

  #table(columns: 2)[covered][cell]
]

#hide(figure(rect[covered drawing], caption: [Covered caption]))

#slide[Costs]
They fell by 12 %.

#slide[Revenue]
It rose by 4 %.
