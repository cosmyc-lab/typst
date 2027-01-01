// Stands for the package that draws levels of energy: the shape of what it
// takes, not its drawing.
#let ao(name, energy, electrons, label: none) = (
  (kind: "ao", name: name, energy: energy, electrons: electrons, label: label),
)
#let connect(a, b) = ((kind: "connect", a: a, b: b),)
#let en-pathway(..values, labels: auto) = (
  (kind: "en-pathway-deferred", pos-args: values.pos(), labels: labels),
)
#let modiagram(..items) = rect(width: 40pt, height: 20pt)
