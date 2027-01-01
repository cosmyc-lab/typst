// diagraph: the source of the graph in DOT, and the labels that are not in
// it: those the document gives, and the formulas.
#let graph(original, defaults, scope, dot, ..args) = {
  let given = defaults + args.named()
  let drawn = original(dot, ..args)
  if type(dot) != str { return drawn }
  // What the package calls to lay the graph out, when it takes `edges`.
  let can-ask = "edges" in defaults and "get-labels" in scope
  if not can-ask {
    let nodes = if type(given.at("labels", default: none)) == dictionary { given.labels.pairs() } else { () }
    let groups = if type(given.at("clusters", default: none)) == dictionary { given.clusters.pairs() } else { () }
    [#metadata((dot: dot, nodes: nodes, groups: groups, edges: ()))#label("cnd-graph")]
    return drawn
  }
  let ask(labels, clusters, edges) = {
    let math = if "math-mode" in defaults { (given.math-mode,) } else { () }
    (scope.get-labels)(..math, labels, (:), clusters, edges, dot)
  }
  // The labels are asked for by name, and the edges by where they go.
  let heads(from, to) = {
    let all = (:)
    for name in to { all.insert(name, all.at(name, default: ()) + (name,)) }
    all
  }
  context {
    let (named, named-groups) = ask(name => name, name => name, heads)
    let (plain, plain-groups) = ask((:), (:), (:))
    let (own, own-groups) = ask(given.labels, given.clusters, given.edges)
    let is-new(label, plain) = label != "" and (label != plain or repr(label).contains("equation("))
    let pick(names, plain, own) = names.zip(plain, own).filter(((_, plain, own)) => is-new(own.label, plain.label)).map(((name, _, own)) => (name.label, own.label))
    let edges = ()
    for (from, plain, own) in named.zip(plain, own) {
      for (to, plain, own) in from.edges_infos.zip(plain.edges_infos, own.edges_infos) {
        edges.push((from.label, to.label, if is-new(own.label, plain.label) { own.label }))
      }
    }
    [#metadata((dot: dot, nodes: pick(named, plain, own), groups: pick(named-groups, plain-groups, own-groups), edges: edges))#label("cnd-graph")]
  }
  drawn
}
