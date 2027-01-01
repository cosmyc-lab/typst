// More texts stand along each side of a grid than it has cells there.
#set document(title: "A grid with more names than cells", author: "CND")
#let mid(x, y, body) = place(dx: x - 50pt, dy: y, box(width: 100pt, align(center, body)))

#figure(block(width: 160pt, height: 130pt, {
  for r in range(3) {
    for c in range(3) {
      place(dx: 40pt + c * 30pt, dy: 30pt + r * 30pt, rect(width: 30pt, height: 30pt))
      mid(55pt + c * 30pt, 41pt + r * 30pt, text(8pt)[#(3 * r + c + 11)])
    }
  }
  for (r, name) in ("p", "q", "r", "s").enumerate() { mid(20pt, 41pt + r * 30pt, text(8pt, name)) }
  for (c, name) in ("t", "u", "v", "w").enumerate() { mid(55pt + c * 30pt, 14pt, text(8pt, name)) }
}), caption: [Grid])
