#set document(title: "Page ends", author: "Jane Doe")
#set page(width: 14cm, height: 12cm, footer: context align(center)[Notebook · #counter(page).display()])

#let bx(x, y, w, h, body, fill: white) = place(dx: x, dy: y, rect(width: w, height: h, fill: fill, stroke: 0.6pt, inset: 0pt, align(center + horizon, body)))
#let ln(from, to, stroke: 0.6pt) = place(line(start: from, end: to, stroke: stroke))
#let head(x, y) = place(polygon(fill: black, (x, y), (x - 2pt, y - 5pt), (x + 2pt, y - 5pt)))
#let dot(x, y, r, fill: black) = place(dx: x - r, dy: y - r, circle(radius: r, fill: fill, stroke: 0.4pt))

// The last thing on its page: the footer is drawn before it ends.
#figure(caption: [Web], kind: image, box(width: 100%, height: 8cm, context {
  bx(20pt, 20pt, 60pt, 18pt)[Hawk]
  bx(20pt, 90pt, 60pt, 18pt)[Mouse]
  bx(130pt, 90pt, 60pt, 18pt)[Beetle]
  ln((50pt, 38pt), (50pt, 90pt))
  head(50pt, 90pt)
  ln((80pt, 38pt), (150pt, 85pt))
}))

#pagebreak()

// Two scales, each in the color of its curve.
#let up(v, step) = 120pt - v / step * 25pt
#figure(caption: [Two scales], kind: image, box(width: 100%, height: 150pt, {
  for i in range(5) {
    place(dx: 20pt, dy: up(i * 10, 10) - 4pt, box(width: 16pt, align(right, text(8pt, fill: blue)[#(i * 10)])))
    place(dx: 210pt, dy: up(i * 5, 5) - 4pt, text(8pt, fill: red)[#(i * 5)])
  }
  for i in range(5) {
    ln((37pt, up(i, 1)), (40pt, up(i, 1)), stroke: 0.4pt)
    ln((205pt, up(i, 1)), (208pt, up(i, 1)), stroke: 0.4pt)
  }
  for i in range(4) { place(dx: 45pt + i * 50pt, dy: 128pt, box(width: 10pt, align(center, text(8pt)[#(i + 1)]))) }
  ln((40pt, 20pt), (40pt, 120pt))
  ln((205pt, 20pt), (205pt, 120pt))
  ln((40pt, 120pt), (205pt, 120pt))
  let at(i, v, step) = (50pt + i * 50pt, up(v, step))
  place(curve(stroke: blue, curve.move(at(0, 10, 10)), curve.line(at(1, 30, 10)), curve.line(at(2, 20, 10)), curve.line(at(3, 40, 10))))
  place(curve(stroke: red, curve.move(at(0, 15, 5)), curve.line(at(1, 5, 5)), curve.line(at(2, 10, 5)), curve.line(at(3, 5, 5))))
  place(dx: 60pt, dy: 22pt, text(8pt, fill: blue.darken(20%))[Rain])
  place(dx: 150pt, dy: 100pt, text(8pt, fill: red.darken(20%))[Snow])
}))

#pagebreak()

// A dot at the end of a short line is an attribute.
#figure(caption: [Entity], kind: image, box(width: 100%, height: 100pt, {
  bx(80pt, 40pt, 60pt, 20pt)[Rider]
  bx(200pt, 40pt, 60pt, 20pt)[Horse]
  ln((140pt, 50pt), (200pt, 50pt))
  ln((95pt, 40pt), (95pt, 32pt))
  dot(95pt, 30pt, 1.7pt)
  place(dx: 64pt, dy: 27pt, text(8pt)[number])
  ln((115pt, 40pt), (115pt, 24pt))
  dot(115pt, 22pt, 1.7pt, fill: white)
  place(dx: 91pt, dy: 16pt, text(8pt)[name])
}))

#pagebreak()

// What each kind of line means is written once, beside the drawing.
#let dashed = (paint: red, dash: "dashed", thickness: 0.6pt)
#figure(caption: [Key], kind: image, box(width: 100%, height: 120pt, {
  bx(20pt, 10pt, 60pt, 18pt)[Marsk]
  bx(160pt, 10pt, 60pt, 18pt)[Vey]
  bx(160pt, 60pt, 60pt, 18pt)[Orlo]
  ln((80pt, 19pt), (160pt, 19pt))
  ln((80pt, 25pt), (160pt, 65pt), stroke: dashed)
  place(dx: 20pt, dy: 92pt, rect(width: 200pt, height: 18pt, stroke: 0.3pt))
  ln((26pt, 101pt), (46pt, 101pt))
  place(dx: 52pt, dy: 98pt, text(8pt)[serves])
  ln((110pt, 101pt), (130pt, 101pt), stroke: dashed)
  place(dx: 136pt, dy: 98pt, text(8pt)[attacks])
}))

#pagebreak()

// Boxes in boxes, each with its name on a strip along its top.
#let zone(name, body, ..more) = rect(inset: 0pt, stroke: 0.6pt, ..more, stack(
  block(width: 100%, fill: silver, inset: 4pt, name),
  block(inset: 6pt, body),
))
#figure(caption: [Zones], kind: image, box(width: 220pt, zone(width: 200pt)[Clinic][
  #grid(columns: 2, column-gutter: 8pt, rect(width: 60pt)[Records], zone(width: 100pt)[Lab][
    #grid(columns: 2, column-gutter: 5pt, rect[Orders], rect[Tests])
  ])
]))

#pagebreak()

// Circles drawn as the pieces they cut each other into.
#let arc(c, r, from, to) = range(25).map(i => {
  let a = from + (to - from) * i / 24
  (c + r * calc.cos(a), 50pt + r * calc.sin(a))
})
#figure(caption: [Languages], kind: image, box(width: 100%, height: 110pt, {
  let (l, r) = ((60pt, 40pt), (100pt, 40pt))
  let piece(..points) = place(polygon(stroke: 0.6pt, ..points.pos().flatten().chunks(2)))
  piece(arc(..l, 60deg, 300deg), arc(..r, 240deg, 120deg))
  piece(arc(..r, -120deg, 120deg), arc(..l, 60deg, -60deg))
  piece(arc(..l, -60deg, 60deg), arc(..r, 120deg, 240deg))
  place(dx: 30pt, dy: 46pt, text(8pt)[Ines])
  place(dx: 70pt, dy: 46pt, text(8pt)[Mona])
  place(dx: 112pt, dy: 46pt, text(8pt)[Jonas])
  place(dx: 2pt, dy: 4pt, text(8pt)[Spanish])
  place(dx: 125pt, dy: 4pt, text(8pt)[German])
}))
