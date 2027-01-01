// Drawings of charts made with `place`: what they say is read off the page.
#set document(title: "Charts", author: "CND")
= Charts
#let txt(x, y, t) = place(dx: x, dy: y, text(8pt, t))
#let axes(w, h, ys, max, title: none) = {
  place(line(start: (0cm, 0cm), end: (0cm, h))); place(line(start: (0cm, h), end: (w, h)))
  for v in ys { place(dx: -.9cm, dy: h - v / max * h - 3pt, box(width: .7cm, align(right, text(8pt)[#v]))) }
  if title != none { place(dx: -1.9cm, dy: h / 2 - 5pt, rotate(-90deg, text(8pt, title))) }
}
#let sales = (("Q1", 120, 90), ("Q2", 180, 110), ("Q3", 150, 160), ("Q4", 240, 200))
#figure(pad(left: 2.2cm, box(width: 10cm, height: 6cm, {
  axes(9cm, 5cm, (0, 50, 100, 150, 200, 250), 250, title: [Revenue (k€)])
  for (i, (q, a, b)) in sales.enumerate() {
    place(dx: .4cm + i * 2.2cm, dy: 5cm - a / 250 * 5cm, rect(width: .7cm, height: a / 250 * 5cm, fill: blue))
    place(dx: 1.1cm + i * 2.2cm, dy: 5cm - b / 250 * 5cm, rect(width: .7cm, height: b / 250 * 5cm, fill: orange))
    txt(.9cm + i * 2.2cm, 5.15cm, q)
  }
  place(dx: 6cm, dy: -.6cm, rect(width: 8pt, height: 8pt, fill: blue)); txt(6.4cm, -.6cm)[Paris]
  place(dx: 7.6cm, dy: -.6cm, rect(width: 8pt, height: 8pt, fill: orange)); txt(8cm, -.6cm)[Lyon]
})), caption: [Sales by quarter])

#let temps = ((0, 2), (4, 1), (8, 6), (12, 14), (16, 17), (20, 9), (24, 4))
#figure(pad(left: 2.2cm, box(width: 10cm, height: 6cm, {
  axes(9cm, 5cm, (0, 5, 10, 15, 20), 20, title: [Temperature (°C)])
  for h in (0, 6, 12, 18, 24) { place(dx: h / 24 * 9cm - .4cm, dy: 5.15cm, box(width: .8cm, align(center, text(8pt)[#h]))) }
  let pts = temps.map(((x, y)) => (x / 24 * 9cm, 5cm - y / 20 * 5cm))
  place(curve(stroke: red, curve.move(pts.first()), ..pts.slice(1).map(p => curve.line(p))))
  txt(3.8cm, 5.65cm)[Hour of the day]
})), caption: [Temperature over a day])

#figure(box(width: 9cm, height: 4.6cm, {
  let rows = (("Search", 62), ("Chat", 45), ("Export", 12))
  for (i, (k, v)) in rows.enumerate() {
    place(dx: 0cm, dy: i * 1.3cm + .25cm, box(width: 1.8cm, align(right, text(8pt, k))))
    place(dx: 2cm, dy: i * 1.3cm, rect(width: v / 10 * 1cm, height: .8cm, fill: green))
    txt(2.1cm + v / 10 * 1cm, i * 1.3cm + .25cm)[#v %]
  }
}), caption: [Use of each feature])

#let slice(from, to, col) = {
  let n = 24; let c = (2.5cm, 2.5cm); let r = 2cm
  let at(i) = { let a = (from + (to - from) * i / n) * 360deg; (c.at(0) + r * calc.sin(a), c.at(1) - r * calc.cos(a)) }
  place(polygon(fill: col, stroke: white, c, ..range(n + 1).map(at)))
}
#figure(box(width: 9cm, height: 5cm, {
  slice(0, .5, blue); slice(.5, .8, red); slice(.8, 1, green)
  for (i, (c, t)) in ((blue, "Rent"), (red, "Wages"), (green, "Energy")).enumerate() {
    place(dx: 5.5cm, dy: 1.5cm + i * .6cm, rect(width: 8pt, height: 8pt, fill: c)); txt(5.95cm, 1.5cm + i * .6cm, t)
  }
}), caption: [Costs])

#figure(pad(left: 2.2cm, box(width: 10cm, height: 6cm, {
  axes(9cm, 5cm, (0, 20, 40, 60, 80, 100), 100)
  for h in (0, 1, 2, 3, 4) { place(dx: h / 4 * 9cm - .4cm, dy: 5.15cm, box(width: .8cm, align(center, text(8pt)[#h]))) }
  for (x, y) in ((.5, 22), (1, 35), (1.5, 41), (2, 58), (3, 77), (3.5, 92)) {
    place(dx: x / 4 * 9cm - 2pt, dy: 5cm - y / 100 * 5cm - 2pt, circle(radius: 2pt, fill: purple))
  }
})), caption: [Hours of study and mark])

// Touching bars between the ticks: each stands for a range.
#figure(pad(left: 2.2cm, box(width: 8cm, height: 4cm, {
  axes(6cm, 3cm, (0, 10, 20), 20, title: [People])
  for a in (0, 10, 20, 30) { place(dx: a / 30 * 6cm - .4cm, dy: 3.1cm, box(width: .8cm, align(center, text(8pt)[#a]))) }
  for (i, n) in (6, 18, 11).enumerate() {
    place(dx: i * 2cm, dy: 3cm - n / 20 * 3cm, rect(width: 2cm, height: n / 20 * 3cm, fill: aqua))
  }
  txt(2.8cm, 3.6cm)[Age]
})), caption: [Ages])

// A wave over an axis in multiples of π, with two ticks up.
#let seg(x0, y0, x1, y1) = place(line(start: (x0, y0), end: (x1, y1)))
#figure(block(width: 240pt, height: 120pt, {
  seg(30pt, 10pt, 30pt, 100pt)
  seg(30pt, 100pt, 230pt, 100pt)
  for (x, v) in ((30pt, $0$), (80pt, $pi / 2$), (130pt, $pi$), (180pt, $(3 pi) / 2$), (230pt, $2 pi$)) {
    seg(x, 97pt, x, 100pt)
    place(dx: x - 20pt, dy: 104pt, box(width: 40pt, align(center, v)))
  }
  for (y, v) in ((90pt, $-1$), (20pt, $1$)) {
    seg(30pt, y, 33pt, y)
    place(dx: 5pt, dy: y - 4pt, box(width: 20pt, align(right, v)))
  }
  place(curve(
    stroke: blue,
    ..range(41).map(i => {
      let p = (30pt + i * 5pt, 55pt - 35pt * calc.sin(i * calc.pi / 20))
      if i == 0 { curve.move(p) } else { curve.line(p) }
    }),
  ))
}), caption: [Wave])

// Axes that cross at zero, a curve drawn in two halves, and points with names.
#figure(block(width: 220pt, height: 220pt, {
  let at(x, y) = (110pt + x * 20pt, 110pt - y * 20pt)
  let join(a, b) = seg(..at(..a), ..at(..b))
  join((-5, 0), (5, 0))
  join((0, -5), (0, 5))
  let put(p, dx, dy, body) = place(dx: p.at(0) + dx - 10pt, dy: p.at(1) + dy, box(width: 20pt, align(center, body)))
  for v in (-4, -2, 2, 4) {
    join((v, -.1), (v, .1))
    put(at(v, 0), 0pt, 4pt, text(8pt)[#v])
    join((-.1, v), (.1, v))
    put(at(0, v), -12pt, -3pt, text(8pt)[#v])
  }
  put(at(0, 0), -6pt, 4pt, text(8pt)[0])
  put(at(5, 0), 6pt, 4pt, $x$)
  put(at(0, 5), -8pt, -6pt, $y$)
  let half(from) = place(curve(stroke: red, ..range(21).map(i => {
    let x = from + i / 10
    if i == 0 { curve.move(at(x, x * x)) } else { curve.line(at(x, x * x)) }
  })))
  half(-2); half(0)
  place(line(start: at(-4, 3), end: at(4, -1), stroke: green)); put(at(4, -1), 6pt, 2pt, $g$)
  for (name, x, y) in (("A", -3, -2), ("B", 3, 1)) {
    let p = at(x, y)
    place(dx: p.at(0) - 2pt, dy: p.at(1) - 2pt, circle(radius: 2pt, fill: blue))
    put(p, 6pt, -11pt, text(8pt, name))
  }
}), caption: [Crossed])

// Box plots as other programs export them: a box is a line that comes back.
#figure(block(width: 180pt, height: 130pt, {
  let loop(x0, y0, x1, y1) = place(curve(
    stroke: black,
    curve.move((x0, y0)), curve.line((x1, y0)), curve.line((x1, y1)), curve.line((x0, y1)), curve.line((x0, y0)),
  ))
  loop(30pt, 5pt, 170pt, 105pt)
  for v in (0, 10, 20) {
    seg(26pt, 105pt - v * 5pt, 30pt, 105pt - v * 5pt)
    place(dx: 4pt, dy: 105pt - v * 5pt - 3pt, box(width: 18pt, align(right, text(8pt)[#v])))
  }
  for (i, (low, first, middle, third, high)) in ((2, 6, 8, 12, 18), (4, 7, 11, 13, 16)).enumerate() {
    let (x, y) = (65pt + i * 70pt, v => 105pt - v * 5pt)
    loop(x - 15pt, y(first), x + 15pt, y(third))
    seg(x - 15pt, y(middle), x + 15pt, y(middle))
    seg(x, y(high), x, y(third))
    seg(x, y(first), x, y(low))
    place(dx: x - 20pt, dy: 112pt, box(width: 40pt, align(center, text(8pt)[#("Old", "New").at(i)])))
  }
}), caption: [Boxes])

// Axes that cross with one number each, and an area filled with strokes.
#figure(block(width: 160pt, height: 140pt, {
  let at(x, y) = (70pt + x * 20pt, 100pt - y * 20pt)
  let join(a, b, ..s) = place(line(start: at(..a), end: at(..b), ..s))
  let put(p, dx, dy, body) = place(dx: p.at(0) + dx, dy: p.at(1) + dy, body)
  join((-3, 0), (4, 0)); join((0, -2), (0, 4.5))
  join((1, -.1), (1, .1)); put(at(1, 0), -2pt, 4pt, text(8pt)[1])
  join((-.1, 1), (.1, 1)); put(at(0, 1), -10pt, -3pt, text(8pt)[1])
  put(at(4, 0), 2pt, 4pt, $x$); put(at(0, 4.5), -8pt, -6pt, $y$)
  for i in range(8) { join((.2 * i, 0), (.2 * i + 1, 1), stroke: gray) }
  place(curve(stroke: blue, ..range(41).map(i => {
    let x = i / 10 - 2
    if i == 0 { curve.move(at(x, x * x - 1)) } else { curve.line(at(x, x * x - 1)) }
  })))
}), caption: [Unit])

// A threshold across the plot, a date, and a note over a peak.
#figure(block(width: 190pt, height: 130pt, {
  let (x, y) = (v => 30pt + v * 30pt, v => 105pt - v * 20pt)
  let seg(a, b, ..s) = place(line(start: a, end: b, ..s))
  seg((x(0), y(0)), (x(5), y(0))); seg((x(0), y(0)), (x(0), y(4.6)))
  for v in range(6) { seg((x(v), y(0)), (x(v), y(0) + 3pt)); place(dx: x(v) - 3pt, dy: y(0) + 6pt, text(8pt)[#v]) }
  for v in range(5) { seg((x(0) - 3pt, y(v)), (x(0), y(v))); place(dx: 12pt, dy: y(v) - 3pt, text(8pt)[#v]) }
  place(curve(stroke: blue, curve.move((x(0), y(1))), ..((1, 2), (2.5, 4), (4, 1), (5, 2)).map(p => curve.line((x(p.at(0)), y(p.at(1)))))))
  place(dx: x(2.5) - 20pt, dy: y(4) - 12pt, box(width: 40pt, align(center, text(8pt)[crisis])))
  seg((x(0), y(2.5)), (x(5), y(2.5)), stroke: (dash: "dashed"))
  place(dx: x(0) + 3pt, dy: y(2.5) - 9pt, text(8pt)[limit])
  seg((x(4.5), y(0)), (x(4.5), y(4.6)), stroke: red)
}), caption: [Rules])
