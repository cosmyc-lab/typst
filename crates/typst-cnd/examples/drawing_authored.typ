// What an author says of a drawing with `cnd.graph` and `cnd.chart`: in a
// figure, around one, around a figure in a figure, over an image, straight in
// the text, in a list item, around a table, and in a theorem.
#import "vendor/cnd.typ"
#set document(title: "Said by the author", author: "typst-cnd")
#set page(width: 14cm, height: auto)

#let boxes(..names) = stack(
  dir: ltr,
  spacing: 1cm,
  ..names.pos().map(name => rect(name)),
)
#let picture = bytes(
  "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'><rect width='40' height='20'/></svg>",
)

= Drawings

#figure(
  cnd.graph(
    kind: "flowchart",
    vertices: (order: [Order], paid: (text: [Paid?], kind: "decision")),
    edges: (("order", "paid"), ("paid", "ship", [yes])),
    boxes[Order][Paid?][ship],
  ),
  caption: [In a figure],
) <in-figure>

#cnd.chart(
  title: "Growth",
  axes: ([Hours], (text: [Bacteria], unit: "million", scale: "linear")),
  series: (
    ([With glucose], ((0, 1), (2, 2.5), (4, none))),
    (kind: "bar", points: ((datetime(year: 2026, month: 1, day: 2), 3),)),
  ),
  figure(boxes[0][2][4][Growth], caption: [Around a figure]),
)

#figure(
  grid(
    columns: 2,
    cnd.graph(edges: (("a", "b"),), figure(boxes[a][b], caption: [Left])),
    cnd.graph(edges: (("c", "d"),), figure(boxes[c][d], caption: [Right])),
  ),
  caption: [Two in one],
)

#figure(
  cnd.graph(edges: (("sun", "leaf", [light]),), image(picture, alt: "A leaf")),
  caption: [An image],
)

Before the image.

#cnd.graph(edges: (("rain", "river"),), image(picture))

Before the boxes.

#cnd.graph(
  vertices: (cloud: [Cloud], host: (text: [Host], parent: "cloud")),
  edges: ((source: "host", target: "disk", direction: "both", kind: "reads"),),
  boxes[Host][disk][A note],
)

After the boxes.

- An item.

  #cnd.graph(edges: (("x", "y"),), boxes[x][y])

- The next one.

#figure(
  cnd.chart(
    axes: ([Year], [Sales]),
    series: (([Sales], ((2024, 3), (2025, 5))),),
    table(columns: 2, [2024], [2025], [3], [5]),
  ),
  caption: [A table],
)

#figure(
  kind: "theorem",
  supplement: [Theorem],
  [
    A theorem says more in its words than the small drawing it holds does.

    #cnd.graph(edges: (("p", "q"),), boxes[p][q])

    Its last words come after the drawing.
  ],
)

The last paragraph.
