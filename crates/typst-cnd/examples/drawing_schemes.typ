// Drawings of set kinds, made with `place`: a family tree, levels of energy,
// a structogram, boxes on a scale of numbers, messages between lifelines
// that run along the page.
#set document(title: "Kinds of drawings", author: "CND")
= Kinds
#let at(x, y, body) = place(dx: x * 1pt, dy: y * 1pt, body)
#let word(x, y, body, w: 60) = at(x - w / 2, y, box(width: w * 1pt, align(center, text(8pt, body))))
#let ln(x0, y0, x1, y1) = place(line(start: (x0 * 1pt, y0 * 1pt), end: (x1 * 1pt, y1 * 1pt)))
#let man(x, y, ..a) = at(x - 12, y, rect(width: 24pt, height: 24pt, ..a))
#let woman(x, y, ..a) = at(x - 12, y, circle(radius: 12pt, ..a))
#let tip(x, y, dx, dy) = place(polygon(
  fill: black,
  (x * 1pt, y * 1pt),
  ((x - 5 * dx - 2 * dy) * 1pt, (y - 5 * dy + 2 * dx) * 1pt),
  ((x - 5 * dx + 2 * dy) * 1pt, (y - 5 * dy - 2 * dx) * 1pt),
))

#figure(box(width: 200pt, height: 130pt, {
  man(30, 0); woman(110, 0, fill: black); word(30, 27)[Karl]; word(110, 27)[Rosa]
  ln(42, 12, 98, 12); ln(70, 12, 70, 60); ln(30, 60, 110, 60)
  ln(30, 60, 30, 80); ln(110, 60, 110, 80)
  woman(30, 80); man(110, 80, fill: black); word(30, 107)[Lina]; word(110, 107)[Otto]
}), caption: [Family])

#figure(box(width: 200pt, height: 130pt, {
  for (y, value, name) in ((10, $-2$, [2p]), (50, $-5$, [2s]), (110, $-10$, [1s])) {
    ln(60, y, 120, y); word(45, y - 4, w: 24, value); word(135, y - 4, w: 24, name)
  }
  ln(80, 118, 80, 102); tip(80, 102, 0, -1); ln(100, 102, 100, 118); tip(100, 118, 0, 1)
}), caption: [Orbitals])

#let step(x, y, w, h, body) = at(x, y, rect(width: w * 1pt, height: h * 1pt, inset: 3pt, align(top, text(8pt, body))))
#figure(box(width: 200pt, height: 100pt, {
  step(0, 0, 200, 90)[count(list)]
  step(10, 15, 190, 60)[while items are left]
  step(20, 30, 180, 45)[]
  place(curve(curve.move((20pt, 30pt)), curve.line((110pt, 55pt)), curve.line((200pt, 30pt))))
  word(110, 33)[n > 9]; word(32, 45, w: 20)[yes]; word(188, 45, w: 20)[no]
  step(20, 55, 90, 20)[print many]; step(110, 55, 90, 20)[print few]
  step(10, 75, 190, 15)[stop]
}), caption: [Count])

#figure(box(width: 240pt, height: 80pt, {
  for i in range(6) { ln(40 + 40 * i, 50, 40 + 40 * i, 54); word(40 + 40 * i, 56, w: 20)[#(2 * i)] }
  ln(40, 50, 240, 50)
  word(20, 8, w: 30)[Task B]; word(20, 33, w: 30)[Task A]
  at(80, 0, rect(width: 40pt, height: 20pt)); at(200, 0, rect(width: 20pt, height: 20pt))
  at(40, 25, rect(width: 40pt, height: 20pt)); at(120, 25, rect(width: 60pt, height: 20pt))
}), caption: [Processor])

#figure(box(width: 240pt, height: 80pt, {
  word(15, 6, w: 30)[Paris]; word(15, 56, w: 30)[Tokyo]
  ln(35, 10, 240, 10); ln(35, 60, 240, 60)
  ln(80, 10, 110, 60); tip(110, 60, 0.5, 0.85); ln(160, 60, 190, 10); tip(190, 10, 0.5, -0.85)
  word(130, 64)[stored]
}), caption: [Replicas])
