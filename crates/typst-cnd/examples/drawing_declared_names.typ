#set document(title: "Drawings", author: "Jane Doe")
#import "@local/fletcher:0.0.1": diagram
#import "@local/pkgdraw:0.1.0": *

#figure(diagram[A][B][A], caption: [Twice]) <twice>

// What a package writes later in the text is not that drawing.
See #context [figure #counter(figure).display()] here.
