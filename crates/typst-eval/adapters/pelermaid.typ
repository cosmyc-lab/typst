// pelermaid: the Mermaid source of the diagram.
#let mermaid(original, defaults, scope, source, ..args) = {
  let written = if type(source) == str { source } else { source.text }
  [#metadata((mermaid: written))#label("cnd-graph")]
  original(source, ..args)
}
