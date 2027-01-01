// More drawings of set kinds, made with `place`: classes, a register, signals
// over time, a process with what goes in and out, a control loop, a mind map
// painted with a brush, shapes an SVG image uses twice, and a picture whose
// parts have their names beside it.
#set document(title: "More kinds of drawings", author: "CND")
= Kinds
#let at(x, y, body) = place(dx: x * 1pt, dy: y * 1pt, body)
#let word(x, y, body, w: 60) = at(x - w / 2, y, box(width: w * 1pt, align(center, text(8pt, body))))
#let ln(x0, y0, x1, y1) = place(line(start: (x0 * 1pt, y0 * 1pt), end: (x1 * 1pt, y1 * 1pt)))
#let tip(x, y, dx, dy) = place(polygon(
  fill: black,
  (x * 1pt, y * 1pt),
  ((x - 5 * dx - 2 * dy) * 1pt, (y - 5 * dy + 2 * dx) * 1pt),
  ((x - 5 * dx + 2 * dy) * 1pt, (y - 5 * dy - 2 * dx) * 1pt),
))

#let class(x, y, name, ..parts) = {
  at(x, y, rect(width: 70pt, height: 18pt, fill: aqua, align(center, text(8pt, name))))
  for (i, part) in parts.pos().enumerate() {
    at(x, y + 18 * (i + 1), rect(width: 70pt, height: 18pt, fill: silver, text(8pt, part)))
  }
}
#figure(box(width: 220pt, height: 60pt, {
  class(0, 0)[Order][total: Money][pay()]
  class(140, 0)[Payment][amount: Money]
  ln(70, 27, 140, 27); tip(140, 27, 1, 0)
}), caption: [Classes])

#figure(box(width: 260pt, height: 90pt, {
  at(0, 20, rect(width: 160pt, height: 20pt))
  for i in range(8) { word(10 + 20 * i, 9, w: 20)[#(7 - i)] }
  ln(60, 20, 60, 40); ln(140, 20, 140, 40)
  word(30, 26)[op]; word(100, 26)[address]; word(150, 26, w: 18)[P]
  place(curve(curve.move((30pt, 44pt)), curve.line((30pt, 80pt)), curve.line((180pt, 80pt))))
  at(184, 76, text(8pt)[What to do])
  place(curve(curve.move((100pt, 44pt)), curve.line((100pt, 60pt)), curve.line((180pt, 60pt))))
  at(184, 56, text(8pt)[Where to read])
}), caption: [Register])

#let trace(y, ..points) = place(curve(stroke: 1pt, ..points.pos().enumerate().map(((i, (x, up))) => {
  (if i == 0 { curve.move } else { curve.line })((x * 1pt, (y - if up { 12 } else { 0 }) * 1pt))
})))
#figure(box(width: 200pt, height: 70pt, {
  for i in range(7) { ln(40 + 20 * i, 10, 40 + 20 * i, 66); word(40 + 20 * i, 0, w: 20)[#i] }
  at(15, 18, box(width: 20pt, align(right, text(8pt)[req])))
  at(15, 45, box(width: 20pt, align(right, text(8pt)[data])))
  trace(28, (40, false), (80, false), (82, true), (120, true), (122, false), (160, false))
  trace(56, (40, false), (59, false), (61, true), (99, true), (101, false), (160, false))
  trace(56, (40, true), (59, true), (61, false), (99, false), (101, true), (160, true))
  word(80, 46, w: 30)[A1]
}), caption: [Signals])

#figure(box(width: 220pt, height: 50pt, {
  at(70, 10, rect(width: 70pt, height: 30pt, align(center + horizon, text(8pt)[Bake])))
  word(20, 10)[Flour]; ln(10, 25, 70, 25); tip(70, 25, 1, 0)
  word(165, 10)[Loaf]; ln(140, 25, 200, 25); tip(200, 25, 1, 0)
}), caption: [Process])

#figure(box(width: 240pt, height: 90pt, {
  at(50, 20, circle(radius: 8pt)); word(58, 6)[error]
  ln(10, 28, 50, 28); tip(50, 28, 1, 0); word(24, 17, w: 30)[target]
  at(110, 18, rect(width: 50pt, height: 20pt, align(center + horizon, text(8pt)[Valve])))
  ln(66, 28, 110, 28); tip(110, 28, 1, 0)
  at(110, 60, rect(width: 50pt, height: 20pt, align(center + horizon, text(8pt)[Sensor])))
  ln(135, 38, 135, 60); tip(135, 60, 0, 1)
  place(curve(curve.move((110pt, 70pt)), curve.line((58pt, 70pt)), curve.line((58pt, 36pt)))); tip(58, 36, 0, -1)
}), caption: [Loop])

#let brush(x0, y0, x1, y1) = {
  let n = 12
  let side(k, s) = {
    let t = k / n
    ((x0 + (x1 - x0) * t) * 1pt, (y0 + (y1 - y0) * t + s * (1.5 + t)) * 1pt)
  }
  place(polygon(fill: blue, ..range(n + 1).map(k => side(k, -1)), ..range(n + 1).rev().map(k => side(k, 1))))
}
#figure(box(width: 240pt, height: 40pt, {
  at(0, 5, rect(width: 60pt, height: 30pt, align(center + horizon, text(8pt)[Water])))
  at(160, 5, rect(width: 60pt, height: 30pt, align(center + horizon, text(8pt)[Rain])))
  brush(64, 20, 156, 22)
}), caption: [Mind map])

#figure(image(width: 200pt, bytes(
  "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 200 60' font-size='10' text-anchor='middle'><defs><g id='b'><rect width='50' height='30' fill='none' stroke='black'/></g></defs><use href='#b' transform='translate(10 10)'/><g transform='translate(40 0)'><use href='#b' transform='translate(90 10)'/></g><text x='35' y='28'>One</text><text x='155' y='28'>Two</text><path d='M60 25H124' stroke='black'/><path d='M130 25l-8 -4v8z'/></svg>",
)), caption: [Used twice])

#let cell(..lines) = box(width: 240pt, height: 80pt, {
  at(60, 5, ellipse(width: 120pt, height: 70pt))
  at(80, 20, circle(radius: 20pt))
  at(95, 32, circle(radius: 7pt, fill: gray, stroke: none))
  lines.pos().join()
})
#figure(cell(
  ln(102, 39, 40, 10), word(18, 5, w: 44)[Nucleolus],
  ln(90, 50, 40, 50), word(18, 46, w: 44)[Nucleus],
  ln(178, 30, 200, 10), word(220, 5, w: 40)[Membrane],
), caption: [Cell])
