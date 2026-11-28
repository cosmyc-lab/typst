// A wide float written as its column fills: the place lands at the top of
// the next page, while the body is drawn at the bottom of the page before.
#set document(title: "Float drawn earlier", author: "typst-cnd")
#set page(columns: 2, height: 9cm, width: 14cm)

= Opening

#lorem(30)

#figure(
  kind: "note",
  supplement: "Note",
  placement: top,
  block(fill: luma(230), inset: 4pt)[A floating note paragraph. #lorem(8)],
) <fig-note>

#lorem(25)

#figure(placement: bottom, scope: "parent", caption: [Wide])[Wide figure text body.] <fig-early>

= Closing

#lorem(40)
