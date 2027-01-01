// Helpers for `box_identity.typ`, defined in a file of their own so that the
// box body's spans come from another file than the paragraph around it.
#let pill(b) = box(fill: luma(230), b)
// A box whose own text, written here, holds a reference: its realized text
// ("Section 1") is not in the unrealized paragraph around it.
#let see(target) = box[RF2 see #ref(target)]
// A card: a box that stacks what is written elsewhere.
#let card(name, note) = box(stroke: 1pt, stack(spacing: 4pt, name, rect(note)))
// A number aligned on its point: each part is a formula in a box of a width.
#let aligned(whole, decimals, error) = {
  let part(side, digits) = box(width: 24pt, align(side, math.equation(digits)))
  part(right, [#whole]) + part(left, decimals) + part(left, error)
}
