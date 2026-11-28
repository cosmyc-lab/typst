// Floats drawn on a later page than the one they are written on, and one
// drawn on its own page: each node's page is where it is drawn.
#set document(title: "Float pages", author: "typst-cnd")
#set page(height: 8cm, width: 10cm, margin: 1cm)

= Top float

Flow before the top float. #lorem(50)

#figure(
  placement: top,
  block(height: 3cm, width: 100%)[Top float body.],
  caption: [Top float caption.],
) <fig-top>

Flow after the top float.

#pagebreak()

= Bottom float

Flow before the bottom float. #lorem(50)

#figure(
  placement: bottom,
  block(height: 3cm, width: 100%)[Bottom float body.],
  caption: [Bottom float caption.],
) <fig-bottom>

Flow after the bottom float.

#pagebreak()

= Staying float

Flow before the staying float.

#figure(
  placement: bottom,
  block(height: 1cm, width: 100%)[Staying float body.],
  caption: [Staying float caption.],
) <fig-stays>

Flow after the staying float.

#set page(columns: 2)

= Wide float

Flow before the wide float. #lorem(45)

#figure(
  placement: bottom,
  scope: "parent",
  block(height: 3cm, width: 100%)[Wide float body.],
  caption: [Wide float caption.],
) <fig-wide>

Flow after the wide float.
