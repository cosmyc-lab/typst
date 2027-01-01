// modiagram: levels of energy with what fills them, and a path through
// energies, by the numbers they were given.
#let levels(original, defaults, scope, ..args) = {
  let items = args.pos().flatten().filter(item => type(item) == dictionary)
  let of(kind) = items.filter(item => item.at("kind", default: none) == kind)
  let number(value) = {
    if type(value) == length { value = value / 1cm }
    str(calc.round(float(value), digits: 4))
  }
  let orbitals = of("ao").sorted(key: orbital => orbital.energy)
  let label(orbital) = if orbital.label in (none, [], "") { orbital.name } else { orbital.label }
  let labels = orbitals.map(label)
  // Two orbitals can bear the same label, one on each side.
  let called(orbital) = {
    let shared = labels.filter(other => other == label(orbital)).len() > 1
    if shared { ([#label(orbital)], " (" + orbital.name + ")") } else { ([#label(orbital)],) }
  }
  let said = ()
  for orbital in orbitals {
    let electrons = orbital.electrons.map(token => (up: "↑", down: "↓", pair: "↑↓").at(token))
    let filled = if electrons.len() == 0 { "empty" } else { electrons.join(" ") }
    said.push(called(orbital) + (": energy " + number(orbital.energy) + ", " + filled,))
  }
  let ends = (:)
  for orbital in orbitals { ends.insert(orbital.name, called(orbital)) }
  for tie in of("connect") {
    if tie.a in ends and tie.b in ends { said.push(ends.at(tie.a) + (" — ",) + ends.at(tie.b)) }
  }
  for path in of("en-pathway-deferred") {
    let names = path.labels
    names = if type(names) == array { names } else if names in (auto, none) { () } else { (names,) }
    let steps = path.pos-args.filter(value => type(value) != dictionary)
    let what = ("energies: ",)
    for (i, value) in steps.enumerate() {
      if i > 0 { what.push(" → ") }
      if i < names.len() and names.at(i) not in (none, [], "") { what += ([#names.at(i)], " = ") }
      what.push(number(value))
    }
    said.push(what)
  }
  if said.len() > 0 [#metadata((kind: "levels of energy", says: said))#std.label("cnd-graph")]
  original(..args)
}
