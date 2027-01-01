// Drawings of links made with `place`: what they say is read off the page.
#set document(title: "Linked drawings", author: "CND")
= Links
#let nd(x, y, t, w: 2.4cm, h: 1cm, ..a) = place(dx: x, dy: y, rect(width: w, height: h, ..a)[#align(center + horizon, t)])
#let head(p, d) = {
  let (x, y) = p
  let (a, b) = if d == "r" { ((x - 5pt, y - 3pt), (x - 5pt, y + 3pt)) } else if d == "l" { ((x + 5pt, y - 3pt), (x + 5pt, y + 3pt)) } else { ((x - 3pt, y - 5pt), (x + 3pt, y - 5pt)) }
  place(polygon(fill: black, p, a, b))
}
#let ar(a, b, d) = { place(line(start: a, end: b)); head(b, d) }
#let txt(x, y, t) = place(dx: x, dy: y, text(8pt, t))

#figure(box(width: 13cm, height: 5cm, {
  nd(0cm, 1cm)[Order form]; nd(5cm, 1cm)[Check stock]; nd(10cm, 0cm)[Ship]; nd(10cm, 3cm)[Refund]
  ar((2.4cm, 1.5cm), (5cm, 1.5cm), "r"); txt(3cm, 1.05cm)[sent by web]
  ar((7.4cm, 1.3cm), (10cm, .5cm), "r"); txt(8.1cm, .35cm)[available]
  ar((7.4cm, 1.7cm), (10cm, 3.5cm), "r"); txt(7.6cm, 2.9cm)[sold out]
}), caption: [Order decision])

#figure(box(width: 13cm, height: 5cm, {
  nd(5cm, 0cm)[CEO]; nd(0cm, 3cm)[Sales]; nd(5cm, 3cm)[Research]; nd(10cm, 3cm)[Finance]
  place(line(start: (6.2cm, 1cm), end: (6.2cm, 2cm)))
  place(line(start: (1.2cm, 2cm), end: (11.2cm, 2cm)))
  for x in (1.2cm, 6.2cm, 11.2cm) { place(line(start: (x, 2cm), end: (x, 3cm))) }
}), caption: [Reporting lines])

#figure(box(width: 13cm, height: 6cm, {
  nd(0cm, 0cm)[Browser]; nd(5cm, 0cm)[Gateway]; nd(10cm, 0cm)[Database]
  for x in (1.2cm, 6.2cm, 11.2cm) { place(line(start: (x, 1cm), end: (x, 6cm), stroke: (dash: "dashed"))) }
  ar((1.2cm, 2cm), (6.2cm, 2cm), "r"); txt(2.6cm, 1.6cm)[POST /login]
  ar((6.2cm, 3cm), (11.2cm, 3cm), "r"); txt(7.6cm, 2.6cm)[find user]
  ar((11.2cm, 4cm), (6.2cm, 4cm), "l"); txt(7.6cm, 3.6cm)[user row]
  ar((6.2cm, 5cm), (1.2cm, 5cm), "l"); txt(2.6cm, 4.6cm)[200 token]
}), caption: [Sign-in sequence])

#figure(box(width: 13cm, height: 5cm, {
  place(dx: 4.4cm, dy: 0cm, rect(width: 8.2cm, height: 3cm, fill: luma(240), radius: 4pt))
  txt(4.6cm, .15cm)[Private network]
  nd(0cm, 1cm, fill: white)[Visitor]; nd(5cm, 1cm, fill: white)[Proxy]; nd(9.6cm, 1cm, fill: white)[Storage]
  ar((2.4cm, 1.5cm), (5cm, 1.5cm), "r"); ar((7.4cm, 1.5cm), (9.6cm, 1.5cm), "r")
}), caption: [Zones])

#figure(box(width: 12cm, height: 3cm, {
  let c(x, t) = place(dx: x, dy: 1cm, circle(radius: .5cm)[#align(center + horizon, t)])
  c(0cm)[$q_0$]; c(4cm)[$q_1$]; c(8cm)[$q_2$]
  place(curve(curve.move((.8cm, 1.1cm)), curve.cubic((2cm, 0cm), (3cm, 0cm), (4.15cm, 1.1cm))))
  place(polygon(fill: black, (4.15cm, 1.1cm), (4.02cm, .92cm), (3.92cm, 1.02cm)))
  txt(2.4cm, .0cm)[a]
  ar((5cm, 1.5cm), (8cm, 1.5cm), "r"); txt(6.4cm, 1.1cm)[b]
}), caption: [Automaton])

#figure(box(width: 11cm, height: 3.2cm, {
  place(dx: 0cm, dy: 0cm)[$A times B$]; place(dx: 6cm, dy: 0cm)[$C$]; place(dx: .3cm, dy: 2.5cm)[$D$]
  ar((1.6cm, .2cm), (5.8cm, .2cm), "r"); txt(3.5cm, -.25cm)[$f$]
  ar((.5cm, .6cm), (.5cm, 2.3cm), "d"); txt(.1cm, 1.3cm)[$g$]
}), caption: [Commutative diagram])

// A long level line between two small nodes is a link, not a time line.
#figure(box(width: 6cm, height: 2cm, {
  nd(0cm, 1cm, w: .6cm, h: .6cm)[f]; nd(4cm, 1cm, w: .6cm, h: .6cm)[g]
  nd(2cm, 0cm, w: .6cm, h: .6cm)[e]
  place(line(start: (.6cm, 1.3cm), end: (4cm, 1.3cm)))
  place(line(start: (2.6cm, .5cm), end: (4cm, 1.1cm)))
}), caption: [Graph])

// A tree of chances starts where nothing is written, and not A is not A.
#figure(box(width: 5cm, height: 3cm, {
  place(line(start: (.2cm, 1.5cm), end: (3cm, .5cm)))
  place(line(start: (.2cm, 1.5cm), end: (3cm, 2.5cm)))
  place(dx: 3.1cm, dy: .3cm, $A$); place(dx: 3.1cm, dy: 2.3cm, $overline(A)$)
  txt(1.2cm, .6cm, [0.3]); txt(1.2cm, 2.2cm, [0.7])
}), caption: [Chances])

// The corners of a triangle have names.
#figure(box(width: 6cm, height: 4cm, {
  place(polygon(stroke: black, (1cm, 3cm), (5cm, 3cm), (2cm, .7cm)))
  place(dx: .6cm, dy: 3cm)[K]; place(dx: 5.1cm, dy: 3cm)[L]; place(dx: 1.9cm, dy: .2cm)[M]
}), caption: [Triangle])

// Three boxes tied two by two, each arrow stopping at its head: the level one
// is no axis with two boxes on it.
#figure(block(width: 200pt, height: 90pt, {
  let node(x, y, name) = place(dx: x, dy: y, rect(width: 20pt, height: 16pt, align(center + horizon, name)))
  let arrow(a, b) = {
    let (dx, dy) = (b.at(0) - a.at(0), b.at(1) - a.at(1))
    let long = calc.sqrt(calc.pow(dx / 1pt, 2) + calc.pow(dy / 1pt, 2)) * 1pt
    let (ux, uy) = (dx / long, dy / long)
    let base = (b.at(0) - ux * 6pt, b.at(1) - uy * 6pt)
    place(line(start: a, end: base))
    place(polygon(stroke: black, b, (base.at(0) - uy * 2pt, base.at(1) + ux * 2pt), (base.at(0) + uy * 2pt, base.at(1) - ux * 2pt)))
  }
  node(0pt, 0pt)[A]; node(160pt, 0pt)[B]; node(80pt, 60pt)[C]
  arrow((20pt, 8pt), (160pt, 8pt)); arrow((10pt, 16pt), (90pt, 60pt)); arrow((170pt, 16pt), (90pt, 60pt))
}), caption: [Relay])

// Forces on a block, and two vectors with their sum.
#let force(from, to, name, dx, dy) = {
  let (x0, y0, x1, y1) = (..from, ..to)
  let long = calc.sqrt(calc.pow((x1 - x0) / 1pt, 2) + calc.pow((y1 - y0) / 1pt, 2))
  let (u, v) = ((x1 - x0) / long, (y1 - y0) / long)
  place(line(start: from, end: to))
  place(polygon(fill: black, to, (x1 - 6 * u + 2 * v, y1 - 6 * v - 2 * u), (x1 - 6 * u - 2 * v, y1 - 6 * v + 2 * u)))
  place(dx: (x0 + x1) / 2 + dx, dy: (y0 + y1) / 2 + dy, name)
}
#figure(block(width: 160pt, height: 120pt, {
  place(dx: 60pt, dy: 45pt, rect(width: 40pt, height: 30pt, align(center + horizon)[$m$]))
  force((80pt, 45pt), (80pt, 5pt), $arrow(N)$, 4pt, -4pt)
  force((80pt, 75pt), (80pt, 115pt), $arrow(P)$, 4pt, -4pt)
}), caption: [Forces])

#figure(block(width: 160pt, height: 90pt, {
  force((10pt, 80pt), (90pt, 80pt), $bold(u)$, 0pt, 3pt)
  force((90pt, 80pt), (130pt, 40pt), $bold(v)$, 6pt, 0pt)
}), caption: [Path])
