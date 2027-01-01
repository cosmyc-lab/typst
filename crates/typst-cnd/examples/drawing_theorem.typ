#set document(title: "Drawings in statements", author: "Jane Doe")
#import "@local/pkgdraw:0.1.0": link

#let statement(body) = figure(kind: "statement", supplement: [Theorem], body)
#show figure.where(kind: "statement"): it => block(align(left, it.body))

#statement[
  Every sequence of these groups induces a longer one
  #align(center, link[Left][Right])
  and that one ends as well.
]

#statement[A map #link[In][Out] is one of the few that keep their order.]

#figure(kind: "scheme", supplement: [Scheme], link[Client][Server])
