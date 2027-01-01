/// Two boxes and an arrow, in a `context` in a `box`, as diagram packages do.
#let link(from, to) = box(context {
  let cell(body) = rect(width: 60pt, height: 20pt, body)
  layout(_ => block(width: 180pt, height: 20pt, {
    place(cell(from))
    place(dx: 120pt, cell(to))
    place(line(start: (60pt, 10pt), end: (120pt, 10pt)))
    place(dx: 112pt, dy: 6pt, polygon(fill: black, (0pt, 0pt), (8pt, 4pt), (0pt, 8pt)))
  }))
})

/// A titled frame: shapes around texts, and no drawing.
#let callout(title, body) = context block(stroke: 1pt, inset: 6pt, {
  block(fill: luma(220), inset: 3pt, title)
  body
})

/// Two boxes tied by a line: the shapes in an SVG image, the texts over it.
#let sketch(from, to) = context block(width: 180pt, height: 20pt, {
  image(width: 180pt, bytes(
    "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 180 20'>
      <g fill='none' stroke='black'>
        <rect x='1' y='1' width='58' height='18'/><rect x='121' y='1' width='58' height='18'/>
        <path d='M59 10H121'/></g></svg>",
  ))
  place(top, dx: 15pt, dy: 6pt, from)
  place(top, dx: 135pt, dy: 6pt, to)
})

/// A package that makes the figure too.
#let figured(from, to) = figure(caption: from, link(from, to))
