#set document(title: "Boxed callouts", author: "CND")
#set page(width: 11cm, height: auto)
#let ac(short) = context [*Artificial* (#short)]
#let callout(title, body, figured: true) = {
  let boxed = align(left, block(box(inset: 1em, width: 100%, fill: aqua, [
    #block(below: 0pt, text(weight: "bold", title))
    #block(body, above: 1em)
  ])))
  if figured { figure(kind: "note", supplement: [Note], boxed) } else { boxed }
}

#callout("Note", [
  First words.

  #ac("AI"): more words.
])

#callout("Tip", figured: false)[Only words with #ac("AI").]

Two labels: #box(fill: red)[new] #box(fill: aqua)[hot].

#let job(name, body) = context box(stroke: 1pt)[
  #name
  #v(1em, weak: true)
  #body
]
#job("Baker")[Bakes: + bread]
#job("Smith")[Shoes horses.]
