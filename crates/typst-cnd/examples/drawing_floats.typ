#set document(title: "Floats", author: "Jane Doe")
#set page(width: 12cm, height: 10cm)
#let pair(a, b) = box(stack(dir: ltr, rect(a), line(length: 1cm, start: (0pt, 9pt)), rect(b)))

#figure(pair[A][B], caption: [In the text])

#figure(pair[C][D], caption: [At the top], placement: top)

#figure(pair[E][F], caption: [At the bottom], placement: bottom)

#lorem(80)

#figure(pair[G][H], caption: [On a later page], placement: auto)
