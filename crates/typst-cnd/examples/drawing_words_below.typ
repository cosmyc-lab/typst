#set document(title: "A sentence", author: "Jane Doe")
#let at(x, y, body) = place(top + left, dx: x - 1cm, dy: y, box(width: 2cm, align(center, body)))
#let tie(a, b) = place(top + left, line(start: a, end: b))

#figure(block(width: 8cm, height: 4cm, {
  at(4cm, 0cm)[S]
  tie((3.8cm, 0.45cm), (2.2cm, 1.05cm)); tie((4.2cm, 0.45cm), (5.8cm, 1.05cm))
  at(2cm, 1.2cm)[NP]; at(6cm, 1.2cm)[VP]
  at(2cm, 1.65cm)[cats]; at(6cm, 1.65cm)[sleep]
  at(1cm, 3cm)[a note]
}), caption: [Sentence])
