// Drawings of a known kind, made by hand: messages in order, tasks under
// their periods, dates along a line, circles that overlap, a loop, an SVG.
#set document(title: "Kinds of drawings", author: "CND")
#set page(width: 16cm, height: auto)
#let at(x, y, body) = place(dx: x, dy: y, body)
#let seg(x0, y0, x1, y1, ..s) = place(line(start: (x0, y0), end: (x1, y1), ..s))
#let to-right(x0, x1, y) = {
  seg(x0, y, x1 - 4pt, y)
  place(polygon(fill: black, (x1 - 6pt, y - 2pt), (x1, y), (x1 - 6pt, y + 2pt)))
}
#let to-left(x0, x1, y) = {
  seg(x0, y, x1 + 4pt, y)
  place(polygon(fill: black, (x1 + 6pt, y - 2pt), (x1, y), (x1 + 6pt, y + 2pt)))
}
#let mid(x, y, body) = place(dx: x - 50pt, dy: y, box(width: 100pt, align(center, body)))

#figure(block(width: 300pt, height: 170pt, {
  for (x, name) in ((50pt, "Shop"), (200pt, "Bank")) {
    place(dx: x - 25pt, dy: 0pt, rect(width: 50pt, height: 18pt, align(center + horizon, name)))
    seg(x, 18pt, x, 165pt, stroke: (dash: "dashed"))
  }
  to-right(50pt, 200pt, 45pt)
  mid(125pt, 34pt)[charge]
  place(dx: 20pt, dy: 60pt, rect(width: 220pt, height: 95pt))
  at(24pt, 63pt, [alt])
  at(60pt, 63pt, [paid])
  to-left(200pt, 50pt, 95pt)
  mid(125pt, 84pt)[receipt]
  at(60pt, 108pt, [refused])
  to-left(200pt, 50pt, 140pt)
  mid(125pt, 129pt)[reason]
}), caption: [Paying])

#figure(block(width: 340pt, height: 100pt, {
  for (i, m) in ("Jan", "Feb", "Mar", "Apr").enumerate() {
    place(dx: 80pt + i * 60pt, rect(width: 60pt, height: 18pt, align(center + horizon, m)))
  }
  for (i, (task, a, b)) in (("Design", 0, 2), ("Build", 1, 4), ("Ship", 3, 4)).enumerate() {
    at(10pt, 26pt + i * 24pt, task)
    place(dx: 80pt + a * 60pt, dy: 25pt + i * 24pt, rect(width: (b - a) * 60pt, height: 10pt, fill: blue))
  }
}), caption: [Plan])

#figure(block(width: 320pt, height: 60pt, {
  seg(0pt, 30pt, 320pt, 30pt)
  for (x, year, what) in ((40pt, "1990", "Web"), (150pt, "2007", "Phone"), (270pt, "2022", "Chat")) {
    seg(x, 26pt, x, 34pt)
    mid(x, 40pt, year)
    mid(x, 12pt, what)
  }
}), caption: [History])

#figure(block(width: 220pt, height: 120pt, {
  place(circle(radius: 55pt, stroke: 1pt))
  place(dx: 70pt, circle(radius: 55pt, stroke: 1pt))
  mid(35pt, 50pt)[Design]
  mid(145pt, 50pt)[Code]
  mid(90pt, 50pt)[UX]
}), caption: [Skills])

#figure(block(width: 200pt, height: 80pt, {
  place(dx: 60pt, dy: 30pt, circle(radius: 16pt, align(center + horizon)[wait]))
  place(curve(
    curve.move((68pt, 31pt)),
    curve.cubic((60pt, 0pt), (92pt, 0pt), (84pt, 31pt)),
  ))
  place(polygon(fill: black, (82pt, 24pt), (84pt, 31pt), (87.5pt, 25pt)))
  mid(76pt, -4pt)[tick]
}), caption: [Loop])

#figure(image(bytes(
  "<svg xmlns='http://www.w3.org/2000/svg' width='300' height='100'><rect x='10' y='30' width='80' height='40' fill='#eef' stroke='black'/><text x='50' y='55' text-anchor='middle' font-family='Libertinus Serif' font-size='14'>Sensor</text><rect x='200' y='30' width='80' height='40' fill='#eef' stroke='black'/><text x='240' y='55' text-anchor='middle' font-family='Libertinus Serif' font-size='14'>Server</text><line x1='90' y1='50' x2='192' y2='50' stroke='black'/><path d='M192 45 L200 50 L192 55 Z'/><text x='145' y='44' text-anchor='middle' font-family='Libertinus Serif' font-size='12'>MQTT</text></svg>",
)), caption: [Wiring])

#figure(block(width: 330pt, height: 150pt, {
  for (i, name) in ("Room A", "Room B", "Room C").enumerate() {
    mid(90pt + i * 90pt, 4pt, name)
  }
  for i in range(4) { seg(45pt + i * 90pt, 0pt, 45pt + i * 90pt, 150pt) }
  for i in range(5) {
    seg(45pt, 25pt + i * 25pt, 315pt, 25pt + i * 25pt)
    mid(22pt, 20pt + i * 25pt, str(8 + i) + ":00")
  }
  let event(column, from, to, body) = place(
    dx: 48pt + column * 90pt,
    dy: 25pt + (from - 8) * 25pt,
    rect(width: 84pt, height: (to - from) * 25pt, fill: aqua, inset: 3pt, body),
  )
  event(0, 8, 10, [Opening])
  event(1, 9, 10, [Workshop])
  event(1, 10, 12, [Panel])
  event(2, 9, 12, [Posters 9:00 to 12:00])
}), caption: [Day])

#figure(block(width: 200pt, height: 130pt, {
  let cells = ((18, 3), (2, 31))
  for (r, row) in cells.enumerate() {
    for (c, value) in row.enumerate() {
      place(dx: 60pt + c * 40pt, dy: 30pt + r * 40pt, rect(width: 40pt, height: 40pt, fill: aqua))
      mid(80pt + c * 40pt, 45pt + r * 40pt, str(value))
    }
  }
  for (i, name) in ("Cat", "Dog").enumerate() {
    mid(45pt, 45pt + i * 40pt, name)
    mid(80pt + i * 40pt, 15pt, name)
  }
  mid(100pt, -4pt)[Predicted]
}), caption: [Confusion])

#figure(block(width: 300pt, height: 40pt, {
  for (i, name) in ("Collect", "Clean", "Train").enumerate() {
    place(dx: i * 100pt, rect(width: 66pt, height: 36pt, fill: aqua, align(center + horizon, name)))
  }
  for i in range(2) {
    place(dx: 70pt + i * 100pt, dy: 10pt, polygon(
      fill: green,
      (0pt, 5pt), (13pt, 5pt), (13pt, 0pt), (26pt, 8pt), (13pt, 16pt), (13pt, 11pt), (0pt, 11pt),
    ))
  }
}), caption: [Steps])

#figure(block(width: 330pt, height: 90pt, {
  seg(10pt, 45pt, 310pt, 45pt)
  for i in range(4) {
    seg(30pt + i * 80pt, 42pt, 30pt + i * 80pt, 48pt)
    mid(30pt + i * 80pt, 50pt, str(1900 + 20 * i))
  }
  for (x, name) in ((50pt, "Radio"), (230pt, "Moon")) {
    seg(x, 25pt, x, 45pt)
    mid(x, 10pt, name)
  }
  place(dx: 110pt, dy: 38pt, rect(width: 40pt, height: 14pt, fill: red.transparentize(60%)))
  mid(130pt, 68pt)[War]
}), caption: [Century])

#figure(block(width: 330pt, height: 90pt, {
  for (i, name) in ("Q1", "Q2", "Q3", "Q4").enumerate() { mid(40pt + i * 80pt, 4pt, name) }
  for i in range(5) { seg(i * 80pt, 0pt, i * 80pt, 90pt) }
  for (i, (name, from, to)) in (("Study", 0, 2), ("Build", 1, 3), ("Launch", 3, 4)).enumerate() {
    place(dx: from * 80pt, dy: 20pt + i * 22pt, rect(width: (to - from) * 80pt, height: 18pt, fill: aqua, inset: 3pt, align(center, name)))
  }
}), caption: [Year])

#figure(block(width: 140pt, height: 140pt, {
  for i in range(3) {
    seg(20pt + i * 50pt, 120pt, 20pt + i * 50pt, 124pt)
    mid(20pt + i * 50pt, 126pt, str(i))
    seg(16pt, 120pt - i * 50pt, 20pt, 120pt - i * 50pt)
    mid(8pt, 116pt - i * 50pt, str(i))
  }
  for x in range(3) {
    for y in range(2) {
      let (px, py) = (20pt + x * 50pt, 120pt - y * 50pt)
      seg(px, py, px, py - 18pt)
      place(dx: px - 2pt, dy: py - 21pt, polygon(fill: black, (0pt, 5pt), (2pt, 0pt), (4pt, 5pt), (2pt, 3pt)))
    }
  }
}), caption: [Wind])

#figure(block(width: 200pt, height: 60pt, {
  for (i, line) in ("low is 1", "", "while low < high", "return low").enumerate() {
    place(dx: 0pt, dy: i * 14pt, [#(i + 1):])
    place(dx: 20pt, dy: i * 14pt, line)
  }
  seg(14pt, 28pt, 14pt, 40pt)
}), caption: [Search])

// The sign of a derivative, and how its function goes.
#figure(block(width: 260pt, height: 100pt, {
  place(rect(width: 260pt, height: 100pt))
  seg(60pt, 0pt, 60pt, 100pt)
  seg(0pt, 25pt, 260pt, 25pt)
  seg(0pt, 50pt, 260pt, 50pt)
  let c(x, y, body) = place(dx: x - 20pt, dy: y, box(width: 40pt, align(center, body)))
  c(30pt, 8pt, [t])
  c(30pt, 33pt, [slope])
  c(30pt, 70pt, [height])
  for (x, v) in ((80pt, 0), (160pt, 3), (240pt, 7)) { c(x, 8pt, [#v]) }
  c(120pt, 33pt, [+])
  c(160pt, 33pt, [0])
  c(200pt, 33pt, [−])
  c(80pt, 86pt, [2])
  c(160pt, 55pt, [9])
  c(240pt, 86pt, [6])
  let arrow(x0, y0, x1, y1, wing) = {
    seg(x0, y0, x1, y1)
    place(polygon(fill: black, (x1, y1), (x1 - 7pt, y1), (x1 - 3pt, y1 + wing)))
  }
  arrow(90pt, 88pt, 150pt, 62pt, 6pt)
  arrow(170pt, 62pt, 230pt, 88pt, -6pt)
}), caption: [Signs])

// A function with no value written, a pole, and the way its curve bends.
#figure(block(width: 260pt, height: 110pt, {
  place(rect(width: 260pt, height: 110pt))
  seg(60pt, 0pt, 60pt, 110pt)
  for y in (25pt, 50pt, 85pt) { seg(0pt, y, 260pt, y) }
  let c(x, y, body) = place(dx: x - 20pt, dy: y, box(width: 40pt, align(center, body)))
  c(30pt, 8pt, [t])
  c(30pt, 33pt, [slope])
  c(30pt, 63pt, [height])
  c(30pt, 93pt, [bend])
  for (x, v) in ((80pt, 0), (160pt, 3), (240pt, 7)) { c(x, 8pt, [#v]) }
  c(120pt, 33pt, [+])
  c(200pt, 33pt, [−])
  for x in (158.5pt, 161.5pt) { seg(x, 28pt, x, 47pt); seg(x, 52pt, x, 83pt) }
  let arrow(x0, y0, x1, y1, wing) = {
    seg(x0, y0, x1, y1)
    place(polygon(fill: black, (x1, y1), (x1 - 7pt, y1), (x1 - 3pt, y1 + wing)))
  }
  arrow(85pt, 80pt, 115pt, 56pt, 6pt)
  arrow(205pt, 56pt, 230pt, 80pt, -6pt)
  c(120pt, 93pt, [∪])
  c(200pt, 93pt, [∩])
}), caption: [Pole])

// Fractions in the texts of a drawing, and a sign that holds over a value.
#figure(block(width: 260pt, height: 60pt, {
  place(rect(width: 260pt, height: 60pt))
  seg(60pt, 0pt, 60pt, 60pt)
  seg(0pt, 30pt, 260pt, 30pt)
  let c(x, y, body) = place(dx: x - 20pt, dy: y, box(width: 40pt, align(center, body)))
  c(30pt, 10pt, $t$)
  c(30pt, 40pt, $1 / (2 t^2)$)
  c(80pt, 10pt, $0$)
  c(140pt, 8pt, $pi / 2$)
  c(200pt, 8pt, $(pi + 1) / 2$)
  c(240pt, 8pt, $3 / 2 pi$)
  seg(200pt, 30pt, 200pt, 60pt)
  c(140pt, 40pt, $+$)
  c(220pt, 40pt, $-$)
}), caption: [Fractions])

// A number line: a stretch of it, with one end taken and not the other.
#figure(block(width: 200pt, height: 30pt, {
  let x(v) = 60pt + v * 20pt
  seg(0pt, 10pt, 200pt, 10pt)
  seg(x(-2), 10pt, x(4), 10pt, stroke: 1.5pt + red)
  place(curve(stroke: red, curve.move((x(-2) + 3pt, 5pt)), curve.line((x(-2), 5pt)), curve.line((x(-2), 15pt)), curve.line((x(-2) + 3pt, 15pt))))
  place(curve(stroke: red, curve.move((x(4) + 3pt, 5pt)), curve.line((x(4), 5pt)), curve.line((x(4), 15pt)), curve.line((x(4) + 3pt, 15pt))))
  place(dx: x(-2) - 5pt, dy: 18pt, text(8pt)[−2])
  place(dx: x(4) - 2pt, dy: 18pt, text(8pt)[4])
}), caption: [Interval])

// Angles around a circle.
#figure(block(width: 160pt, height: 160pt, {
  place(dx: 30pt, dy: 30pt, circle(radius: 50pt))
  seg(20pt, 80pt, 140pt, 80pt); seg(80pt, 20pt, 80pt, 140pt)
  for turn in range(0, 360, step: 60) {
    let (x, y) = (80pt + 62pt * calc.cos(turn * 1deg), 80pt - 62pt * calc.sin(turn * 1deg))
    place(dx: x - 15pt, dy: y - 4pt, box(width: 30pt, align(center, text(8pt)[#turn°])))
  }
}), caption: [Angles])

#figure(block(width: 360pt, height: 90pt, {
  for (i, name) in ("May", "June", "July").enumerate() { mid(100pt + i * 100pt, 4pt, name) }
  for i in range(12) { mid(62.5pt + i * 25pt, 20pt, str(calc.rem(i, 4) + 1)) }
  for i in range(4) { seg(50pt + i * 100pt, 0pt, 50pt + i * 100pt, 90pt) }
  for (i, (name, from, to)) in (("Read", 1, 3), ("Write", 3, 9), ("Print", 11, 12)).enumerate() {
    place(dx: 0pt, dy: 36pt + i * 18pt, name)
    seg(50pt + from * 25pt, 41pt + i * 18pt, 50pt + to * 25pt, 41pt + i * 18pt)
  }
}), caption: [Weeks])

#let cells(x, name) = {
  place(dx: x, rect(width: 20pt, height: 20pt))
  place(dx: x + 20pt, rect(width: 20pt, height: 20pt))
  mid(x + 10pt, 5pt, name)
}
#let next(x) = {
  seg(x + 30pt, 10pt, x + 54pt, 10pt)
  place(dx: x + 54pt, dy: 7pt, polygon(fill: black, (0pt, 0pt), (6pt, 3pt), (0pt, 6pt)))
}

#figure(block(width: 180pt, height: 20pt, {
  for (i, name) in ("Ann", "Bob", "Cy").enumerate() { cells(i * 60pt, text(8pt, name)) }
  for i in range(2) { next(i * 60pt) }
}), caption: [Cells])

#figure(block(width: 180pt, height: 20pt, {
  for (i, name) in ("Dan", "Eve", "Flo").enumerate() {
    for y in (0pt, 20pt) { seg(i * 60pt, y, i * 60pt + 40pt, y) }
    for x in range(3) { seg(i * 60pt + x * 20pt, 0pt, i * 60pt + x * 20pt, 20pt) }
    mid(i * 60pt + 10pt, 5pt, text(8pt, name))
  }
  for i in range(2) { next(i * 60pt) }
}), caption: [Ruled])

// Two sets of dots, each named beside it.
#figure(block(width: 220pt, height: 130pt, {
  let dot(x, y) = place(dx: x - 2pt, dy: y - 2pt, circle(radius: 2pt, fill: blue, stroke: none))
  for x in (60pt, 160pt) { place(dx: x - 35pt, ellipse(width: 70pt, height: 130pt)) }
  for (i, name) in ("Ada", "Ben", "Cleo").enumerate() {
    dot(70pt, 25pt + i * 40pt)
    place(dx: 30pt, dy: 21pt + i * 40pt, box(width: 35pt, align(right, text(8pt, name))))
  }
  for (i, name) in ("tea", "milk", "juice").enumerate() {
    dot(150pt, 25pt + i * 40pt)
    at(155pt, 21pt + i * 40pt, text(8pt, name))
  }
  seg(70pt, 25pt, 150pt, 65pt); seg(70pt, 65pt, 150pt, 25pt); seg(70pt, 105pt, 150pt, 65pt)
}), caption: [Tastes])

// An arrow that ends on a frame goes to what the frame is called.
#figure(block(width: 200pt, height: 150pt, {
  let named(x, y, name) = {
    place(dx: x - 25pt, dy: y, rect(width: 50pt, height: 20pt))
    mid(x, y + 6pt, text(8pt, name))
  }
  let down(x, y0, y1) = {
    seg(x, y0, x, y1 - 4pt)
    place(polygon(fill: black, (x - 2pt, y1 - 6pt), (x, y1), (x + 2pt, y1 - 6pt)))
  }
  named(50pt, 0pt, [Web]); named(140pt, 0pt, [Mobile])
  place(dx: 10pt, dy: 50pt, rect(width: 180pt, height: 95pt))
  at(15pt, 55pt, text(8pt)[Backend])
  named(140pt, 65pt, [Gateway]); named(140pt, 115pt, [Store])
  down(50pt, 20pt, 50pt); down(140pt, 85pt, 115pt)
}), caption: [Service])
