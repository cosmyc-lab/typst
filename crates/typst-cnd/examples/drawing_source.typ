#set document(title: "Drawings", author: "Jane Doe")
#import "@local/pkgdraw:0.1.0": figured, link

#figure(link([Client], [Server]), caption: [Written])

#let flow = link([First], [Second])
#figure(caption: [Named], flow)

#figure(caption: [Block])[#link[In][Out]]

#figured[Left][Right]
