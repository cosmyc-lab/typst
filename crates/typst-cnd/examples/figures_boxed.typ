// A figure in a box is a figure, and has its caption: figures side by side, one
// in a sentence.
#set document(title: "Figures boxed", author: "typst-cnd")

#box[#figure(rect[A map], caption: [The way to the library#footnote[Drawn in 1998.]])]
#box[#figure(rect[A plan], caption: [The reading room])]

The sign #box[#figure(rect[Open], caption: [The door])] is on the door.
