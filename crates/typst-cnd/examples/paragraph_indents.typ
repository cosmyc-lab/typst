#set document(title: "Paragraph indents", author: "CND")
#set par(
  first-line-indent: (amount: 1.5em, all: true),
  hanging-indent: 0.5em,
  leading: 1em,
  spacing: 1.8em,
)
#show par: set text(fill: navy)

= Containers

A paragraph of the text, whose first line is set in.

#block(inset: 4pt, stroke: 1pt)[The words of a block, long enough to take a second line in a page of this width, are set as they are.]

#grid(columns: 2, gutter: 1em, [Left cell], [Right cell])

#table(columns: 2, [Name], [Value], [Width], [12 mm])

Text with a #box(stroke: 1pt, inset: 2pt)[boxed word] in its line.

#figure(rect(inset: 6pt)[Framed words], caption: [A frame])

- First item
- Second item#footnote[A note at the bottom.]
