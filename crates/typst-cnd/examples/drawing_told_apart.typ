// Drawings that are of a kind of their own: a family with its names beside
// it, a time line with slanted names, a ring, the map of a network, the
// section of a street, the fields of a frame.
#set document(title: "Told apart", author: "Jane Doe")
#set page(width: 300pt, height: auto, margin: 20pt)
#set text(8pt)

#let ln(a, b, stroke: 0.8pt) = place(line(start: a, end: b, stroke: stroke))
#let at(x, y, body) = place(dx: x, dy: y, body)
#let red = rgb("#d1495b")
#let blue = rgb("#2f6db5")

#let man(x, y, name, fill: none) = {
  at(x, y, rect(width: 14pt, height: 14pt, fill: fill, stroke: 0.8pt))
  at(x + 18pt, y + 4pt, name)
}
#let woman(x, y, name, fill: none) = {
  at(x, y, circle(radius: 7pt, fill: fill, stroke: 0.8pt))
  at(x + 18pt, y + 4pt, name)
}
#figure(caption: [Family], kind: image, box(width: 100%, height: 120pt, {
  man(20pt, 0pt)[Anders]
  woman(100pt, 0pt, fill: yellow)[Berit]
  ln((27pt, 14pt), (27pt, 24pt)); ln((107pt, 14pt), (107pt, 24pt)); ln((27pt, 24pt), (107pt, 24pt))
  ln((67pt, 24pt), (67pt, 44pt))
  // The line down to the children is a little off.
  ln((69pt, 44pt), (127pt, 44pt)); ln((69pt, 44pt), (69pt, 54pt)); ln((127pt, 44pt), (127pt, 54pt))
  woman(62pt, 54pt)[Karen]
  man(120pt, 54pt, fill: yellow)[Ole]
  at(20pt, 95pt, rect(width: 7pt, height: 7pt, stroke: 0.6pt)); at(30pt, 95pt)[man]
  at(70pt, 95pt, circle(radius: 3.5pt, stroke: 0.6pt)); at(80pt, 95pt)[woman]
  at(120pt, 95pt, rect(width: 7pt, height: 7pt, fill: yellow, stroke: 0.6pt)); at(130pt, 95pt)[baker]
}))

#pagebreak()

#figure(caption: [Time], kind: image, box(width: 100%, height: 110pt, {
  ln((10pt, 80pt), (230pt, 80pt))
  for (i, year) in (1800, 1820, 1840, 1860, 1880, 1900).enumerate() {
    let x = 20pt + i * 40pt
    ln((x, 78pt), (x, 82pt))
    at(x - 8pt, 86pt)[#year]
  }
  for (year, name) in ((1810, [Opening]), (1822, [First clock]), (1834, [Fire upstairs]), (1890, [Closing])) {
    let x = 20pt + (year - 1800) * 2pt
    ln((x, 80pt), (x, 68pt))
    at(x - 8pt, 58pt)[#year]
    at(x - 4pt, 48pt, rotate(-35deg, origin: left + bottom, box(name)))
  }
}))

#pagebreak()

#let sector(from, to, fill) = {
  let on(r, a) = (50pt + r * calc.cos(a), 50pt + r * calc.sin(a))
  let turn = range(13).map(i => from + (to - from) * i / 12)
  place(polygon(fill: fill, stroke: white, ..turn.map(a => on(40pt, a)), ..turn.rev().map(a => on(20pt, a))))
}
#figure(caption: [Ring], kind: image, box(width: 100%, height: 110pt, {
  sector(0deg, 180deg, red)
  sector(180deg, 270deg, blue)
  sector(270deg, 360deg, orange)
  at(38pt, 47pt)[200 t]
  at(44pt, 76pt, text(white)[50 %]); at(44pt, 96pt)[Oats]
  at(20pt, 26pt, text(white)[25 %]); at(0pt, 12pt)[Rye]
  at(64pt, 26pt, text(white)[25 %]); at(86pt, 12pt)[Maize]
}))

#pagebreak()

#let stop(x, y, name) = {
  at(x - 4pt, y - 4pt, circle(radius: 4pt, fill: white, stroke: 1pt))
  at(x + 6pt, y - 11pt, name)
}
#figure(caption: [Network], kind: image, box(width: 100%, height: 120pt, {
  let dashed = (paint: blue, thickness: 3pt, dash: "dashed")
  ln((10pt, 20pt), (210pt, 20pt), stroke: 3pt + red)
  place(curve(stroke: 3pt + blue, curve.move((60pt, 80pt)), curve.line((110pt, 20pt)), curve.line((160pt, 60pt))))
  ln((160pt, 60pt), (210pt, 60pt), stroke: dashed)
  stop(10pt, 20pt)[Airport]; stop(60pt, 20pt)[Mill]; stop(110pt, 20pt)[Centre]; stop(210pt, 20pt)[Field]
  stop(60pt, 80pt)[Abbey]; stop(160pt, 60pt)[Dock]; stop(210pt, 60pt)[Quay]
  for (i, (stroke, name)) in ((red, [Line 1]), (blue, [Line 2]), ((paint: gray, dash: "dashed"), [planned])).enumerate() {
    ln((110pt, 90pt + 10pt * i), (130pt, 90pt + 10pt * i), stroke: stroke)
    at(135pt, 87pt + 10pt * i, name)
  }
}))

#pagebreak()

#figure(caption: [Street], kind: image, box(width: 100%, height: 50pt, {
  let x = 10pt
  for (name, wide) in (([Footway], 50pt), ([Track], 40pt), ([Lane], 80pt)) {
    at(x, 0pt, rect(width: wide, height: 24pt, fill: silver, stroke: 0.6pt, align(center + horizon, name)))
    ln((x, 32pt), (x + wide, 32pt), stroke: 0.5pt)
    ln((x, 29pt), (x, 35pt), stroke: 0.5pt)
    ln((x + wide, 29pt), (x + wide, 35pt), stroke: 0.5pt)
    at(x, 36pt, box(width: wide, align(center)[#(wide / 20pt)]))
    x += wide
  }
}))

#pagebreak()

#let part(wide, name) = box(width: wide, height: 20pt, stroke: 0.7pt, align(center + horizon, name))
#figure(caption: [Frame], kind: image, box(width: 100%, height: 80pt, {
  at(0pt, 6pt)[Inner frame]
  at(70pt, 0pt, stack(dir: ltr, part(40pt)[id], part(30pt)[time], part(50pt)[flags]))
  at(0pt, 56pt)[Outer frame]
  at(70pt, 50pt, stack(dir: ltr, part(80pt)[inner frame], part(60pt)[signature]))
  ln((70pt, 20pt), (70pt, 50pt), stroke: (dash: "dashed"))
  ln((190pt, 20pt), (150pt, 50pt), stroke: (dash: "dashed"))
}))
