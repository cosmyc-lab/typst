// Formulas built by `context` blocks, as packages build derivatives,
// quantities and reactions.
#set document(title: "Formula contexts", author: "CND")
#let ratio(a, b) = context math.frac(a, b)
#let twice(body) = context { ratio(body, body) }
#let phantom(it) = hide(it)

The rate is $ratio(d x, d t)$ here.

$ ratio(d f, d x) + twice(y) = R^(mu phantom(nu))_(phantom(mu) nu) $

$ attach(k, t: "", b: "") + 1 $
