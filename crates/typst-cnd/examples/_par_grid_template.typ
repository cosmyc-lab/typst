// A template that sets every paragraph in the right column of a grid.
#let resume(body) = {
  show par: it => grid(columns: (15%, 1fr), [], it)
  body
}
#let job(place, body) = {
  grid(columns: 2, [], place)
  pad(left: 2em, body)
}
