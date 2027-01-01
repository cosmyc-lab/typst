#set document(title: "Drawings whose nodes stand close", author: "Test")
#set page(width: 300pt, height: 260pt)

#let node(x, y, body) = place(dx: x - 13pt, dy: y - 13pt, circle(
  radius: 13pt,
  fill: luma(230),
  align(center + horizon, body),
))
// An arrow as thick as pale: a line, and a solid head that leaves little of it.
#let arrow(from, to, bare: false) = {
  let (dx, dy) = (to.at(0) - from.at(0), to.at(1) - from.at(1))
  let long = calc.sqrt(calc.pow(dx.pt(), 2) + calc.pow(dy.pt(), 2)) * 1pt
  let (ux, uy) = (dx / long, dy / long)
  let at(along, across) = (
    to.at(0) - along * ux - across * uy,
    to.at(1) - along * uy + across * ux,
  )
  if not bare { place(line(start: from, end: at(5pt, 0pt), stroke: luma(230) + 1pt)) }
  place(polygon(fill: luma(230), at(0pt, 0pt), at(6pt, 3pt), at(6pt, -3pt)))
}

#figure(
  box(width: 200pt, height: 100pt, {
    node(100pt, 14pt)[1]
    node(60pt, 50pt)[2]
    node(140pt, 50pt)[3]
    node(60pt, 86pt)[4]
    node(140pt, 86pt)[5]
    arrow((88pt, 25pt), (74pt, 38pt))
    arrow((112pt, 25pt), (126pt, 38pt))
    arrow((60pt, 65pt), (60pt, 72pt), bare: true)
    arrow((140pt, 65pt), (140pt, 72pt), bare: true)
  }),
  caption: [Tree],
)

#let named(x, y, body) = place(dx: x - 4pt, dy: y - 5pt, text(size: 9pt, body))
#figure(
  box(width: 200pt, height: 100pt, {
    place(polygon(stroke: 0.6pt, (20pt, 90pt), (180pt, 90pt), (110pt, 10pt)))
    place(line(start: (105pt, 62pt), end: (20pt, 90pt), stroke: 0.6pt))
    place(line(start: (105pt, 62pt), end: (180pt, 90pt), stroke: 0.6pt))
    place(line(start: (105pt, 62pt), end: (110pt, 10pt), stroke: 0.6pt))
    named(12pt, 94pt)[$C$]
    named(188pt, 94pt)[$B$]
    named(110pt, 3pt)[$A$]
    named(114pt, 57pt)[$D$]
    named(100pt, 97pt)[$a$]
    named(56pt, 47pt)[$b$]
    named(154pt, 47pt)[$c$]
    named(114pt, 36pt)[$u$]
    named(140pt, 70pt)[$v$]
    named(66pt, 70pt)[$w$]
  }),
  caption: [Triangle],
)

#pagebreak()

// Two sets and their pairs: a column of numbers is no axis when lines tie it.
#figure(
  box(width: 160pt, height: 90pt, {
    let at(x, y, body) = place(dx: x, dy: y, box(width: 10pt, align(center, body)))
    for (i, name) in ("a", "b", "c").enumerate() { at(0pt, i * 30pt, name) }
    for i in range(3) { at(120pt, i * 30pt, str(i + 1)) }
    let pair(i, j) = place(line(start: (11pt, i * 30pt + 5pt), end: (119pt, j * 30pt + 5pt)))
    pair(0, 0)
    pair(0, 1)
    pair(1, 2)
    pair(2, 1)
  }),
  caption: [Pairs],
)
