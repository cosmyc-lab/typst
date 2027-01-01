// finite: the transitions of an automaton as it was specified.
#let automaton(original, defaults, scope, spec, ..args) = {
  let named = args.named()
  let parsed = (scope.create-automaton)(
    spec,
    initial: named.at("initial", default: auto),
    final: named.at("final", default: auto),
    labels: named.at("labels", default: (:)),
    input-labels: named.at("input-labels", default: (:)),
  )
  let read = parsed.at("input-labels", default: (:))
  let name(state) = [#parsed.labels.at(state, default: state)]
  let edges = ()
  if parsed.initial != none {
    edges.push(("to": parsed.initial, text: "Start", marks: ((pos: 1, kind: "head"),)))
  }
  for (state, transitions) in parsed.transitions {
    for (to, inputs) in transitions {
      edges.push((
        "from": state,
        "to": to,
        text: inputs.map(input => [#read.at(input, default: input)]).join([, ]),
        marks: ((pos: 1, kind: "head"),),
      ))
    }
  }
  let said = (
    kind: "state",
    vertices: parsed.states.map(state => (key: state, text: name(state), double: state in parsed.final)),
    edges: edges,
  )
  [#metadata(said)#label("cnd-graph")]
  original(spec, ..args)
}
