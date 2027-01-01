// A theme that prints a slide's title in the page's header only, over the
// pages its content appears on.
#set document(title: "Slides", author: "CND")
#let slide(title, ..steps) = for step in steps.pos() {
  page(width: 16cm, height: 9cm, header: [*#title* #h(1fr) Acme], step)
}
#slide([Budget], [Rent.], [Rent and power.])
#slide([Risks], [Late crates.])
#slide([Plan], [One more truck.])
#slide([Thanks], [Questions?])
#slide([Annex], [Figures.])
