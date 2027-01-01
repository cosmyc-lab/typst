/// What the real package hands to its `render` option, for the names in a
/// chain: enough for the adapter that stands around `diagram`.
#let diagram(
  ..names,
  mark: (pos: 1.0, tip: true, sharpness: 25deg),
  broken: false,
  render: (grid, nodes, edges, options) => stack(dir: ltr, spacing: 1em, ..nodes.map(n => n.label)),
) = context {
  let at(i) = (i * 60pt, 0pt)
  let nodes = names.pos().enumerate().map(((i, name)) => (
    label: name, enclose: (), extrude: (0pt,), stroke: 1pt, size: (20pt, 10pt), pos: (uv: (float.nan, float.nan), xyz: at(i)),
  ))
  let edges = range(nodes.len() - 1).map(i => (
    label: none, is-crossing-background: false, marks: (mark,), final-vertices: (at(i), at(i + 1)),
  ))
  // A version that names its fields otherwise.
  if broken { nodes = nodes.map(node => (label: node.label)) }
  render((:), nodes, edges, (:))
}
