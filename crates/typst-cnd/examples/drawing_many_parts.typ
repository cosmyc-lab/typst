// Drawings of many parts: what reads each part against all the others takes
// minutes where these take a moment.
#set document(title: "Drawings of many parts", author: "CND")

#figure(
  box(width: 16cm, height: 8cm, for i in range(1000) {
    place(dx: calc.rem(i, 40) * 4mm, dy: calc.quo(i, 40) * 3mm, rect(
      width: 4mm,
      height: 3mm,
      fill: rgb(calc.rem(i, 255), 0, 90),
      text(4pt)[#calc.rem(i * 7, 100)],
    ))
  }),
  caption: [Heat map],
)

#figure(
  box(width: 16cm, height: 18cm, for i in range(400) {
    let (x, y) = (calc.rem(i, 15) * 10mm, calc.quo(i, 15) * 6mm)
    place(dx: x, dy: y, rect(width: 6mm, height: 4mm, text(4pt)[n#i]))
    place(dx: x + 6mm, dy: y + 2mm, line(length: 4mm))
    place(dx: x + 9mm, dy: y + 1.5mm, polygon(
      fill: black,
      (0mm, 0mm),
      (1mm, 0.5mm),
      (0mm, 1mm),
    ))
  }),
  caption: [Chain],
)

// Boxes that a context block returns, in one paragraph.
#let boxed(i) = context box[box #i]
#for i in range(2000) [word #boxed(i) ]
