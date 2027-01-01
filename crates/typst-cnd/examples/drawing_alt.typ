#set document(title: "Drawings", author: "Jane Doe")
#let picture = block(width: 180pt, height: 20pt, {
  place(rect(width: 60pt, height: 20pt)[Client])
  place(dx: 120pt, rect(width: 60pt, height: 20pt)[Server])
  place(line(start: (60pt, 10pt), end: (120pt, 10pt)))
  place(dx: 112pt, dy: 6pt, polygon(fill: black, (0pt, 0pt), (8pt, 4pt), (0pt, 8pt)))
})

#figure(picture, caption: [Named only], alt: "Architecture")
#figure(picture, caption: [Said in full], alt: "The client asks the server.")
