// commute: the objects and the arrows it is given. It draws the arrows as
// signs of a font, turned, so nothing can be read from their strokes.
#let commutative-diagram(original, defaults, scope, ..args) = {
  let entities = args.pos()
  let nodes = entities.filter(entity => entity.kind == "node")
  let key(end) = {
    let is-end(node) = if type(end) == array { node.pos == end } else { node.id == repr(end) }
    let node = nodes.position(is-end)
    if node != none { str(node) }
  }
  let said = (
    vertices: nodes.enumerate().map(((i, node)) => (key: str(i), text: node.label)),
    edges: entities.filter(entity => entity.kind == "arrow").map(arrow => (
      "from": key(arrow.start),
      "to": key(arrow.end),
      text: arrow.label,
      marks: ((pos: 1, kind: "head"),),
    )).dedup(),
  )
  [#metadata(said)#label("cnd-graph")]
  original(..args)
}
