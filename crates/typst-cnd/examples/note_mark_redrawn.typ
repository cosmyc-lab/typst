// A template that draws a note's mark again in its entry: when the note is
// printed before its mark, Typst loses track of it, and it is still a note.
#set document(title: "Note mark redrawn", author: "typst-cnd")
#show footnote.entry: it => { it.note; h(2pt); it.note.body }
#set page(width: 12cm, height: 5cm, margin: 1cm)

[]

Before #grid(columns: 2, gutter: 4pt,
  [The loan#footnote[It runs for thirty days from the day the reader signs, holidays included, and starts again at each renewal.] ends],
  table(columns: 3, [One cell]),
) after
