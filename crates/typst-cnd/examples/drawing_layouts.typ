// Drawings where the place of a shape is what it says: layers, a record,
// frames inside frames, box plots.
#set document(title: "Layouts of drawings", author: "CND")
#set page(width: 16cm, height: auto)
#let cell(x, y, w, h, body) = place(dx: x, dy: y, rect(
  width: w,
  height: h,
  inset: 0pt,
  align(center + horizon, body),
))
#let frame(x, y, w, h, name) = {
  place(dx: x, dy: y, rect(width: w, height: h))
  place(dx: x + 4pt, dy: y + 4pt, name)
}
#let seg(x0, y0, x1, y1) = place(line(start: (x0, y0), end: (x1, y1)))

#figure(block(width: 200pt, height: 90pt, {
  for (i, name) in ("Transport", "Network", "Link").enumerate() {
    cell(20pt, i * 30pt, 120pt, 30pt, name)
  }
}), caption: [Layers])

#figure(block(width: 200pt, height: 30pt, {
  for (i, name) in ("Version", "Length", "Payload").enumerate() {
    cell(i * 60pt, 0pt, 60pt, 25pt, name)
  }
}), caption: [Record])

#figure(block(width: 260pt, height: 140pt, {
  frame(0pt, 0pt, 250pt, 130pt, [Region])
  frame(10pt, 25pt, 130pt, 95pt, [Network])
  cell(20pt, 60pt, 40pt, 25pt, [Web])
  cell(85pt, 60pt, 40pt, 25pt, [Base])
  cell(170pt, 60pt, 50pt, 25pt, [Files])
}), caption: [Frames])

// One value is 10pt; 0 is at 110pt.
#figure(block(width: 200pt, height: 140pt, {
  seg(30pt, 5pt, 30pt, 110pt)
  for v in (0, 2, 4, 6, 8, 10) {
    place(dx: 0pt, dy: 110pt - v * 10pt - 4pt, box(width: 24pt, align(right, [#v])))
    seg(27pt, 110pt - v * 10pt, 30pt, 110pt - v * 10pt)
  }
  let plot(x, name, low, first, mid, third, high) = {
    let y(v) = 110pt - v * 10pt
    place(dx: x - 15pt, dy: y(third), rect(width: 30pt, height: (third - first) * 10pt))
    seg(x - 15pt, y(mid), x + 15pt, y(mid))
    if high > third { seg(x, y(high), x, y(third)) }
    if low < first { seg(x, y(first), x, y(low)) }
    place(dx: x - 20pt, dy: 116pt, box(width: 40pt, align(center, name)))
  }
  plot(70pt, [Old], 1, 3, 4, 6, 9)
  plot(130pt, [New], 1, 2, 3, 5, 5)
  place(dx: 128pt, dy: 28pt, circle(radius: 2pt))
}), caption: [Delays])

// The keys of a node side by side; two of its links leave slowly.
#figure(block(width: 300pt, height: 80pt, {
  let keys(x, y, ..names) = for (i, name) in names.pos().enumerate() {
    cell(x + i * 20pt, y, 20pt, 18pt, name)
  }
  seg(120pt, 18pt, 30pt, 40pt)
  seg(140pt, 18pt, 260pt, 40pt)
  keys(120pt, 0pt, [K], [])
  keys(10pt, 40pt, [C], [F])
  keys(240pt, 40pt, [N], [S])
}), caption: [Keys])

// 1 is 2pt thick.
#figure(block(width: 260pt, height: 110pt, {
  let bar(x, y, n) = place(dx: x, dy: y, rect(width: 6pt, height: 2pt * n, fill: navy))
  let band(x0, y0, x1, y1, n) = place(curve(
    fill: aqua.transparentize(60%),
    curve.move((x0, y0)),
    curve.cubic((x0 + 40pt, y0), (x1 - 40pt, y1), (x1, y1)),
    curve.line((x1, y1 + 2pt * n)),
    curve.cubic((x1 - 40pt, y1 + 2pt * n), (x0 + 40pt, y0 + 2pt * n), (x0, y0 + 2pt * n)),
    curve.close(mode: "straight"),
  ))
  bar(60pt, 20pt, 30)
  bar(180pt, 5pt, 18)
  bar(180pt, 65pt, 12)
  band(66pt, 20pt, 180pt, 5pt, 18)
  band(66pt, 56pt, 180pt, 65pt, 12)
  place(dx: 20pt, dy: 45pt, [Gas 30])
  place(dx: 192pt, dy: 18pt, [Heat])
  place(dx: 192pt, dy: 72pt, [Power])
}), caption: [Flows])
