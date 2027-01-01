#set document(title: "Boxes in boxes", author: "CND")
// The pieces a box in a box lays out are said once.
#box(box(height: 1cm, { place(dx: 2cm)[Second piece]; place[First piece] }))

Words #box(context box({ block[one]; block[two] })) around.
