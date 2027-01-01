// typed-smiles: the molecules as they were written, in SMILES, and the
// arrows of a reaction between them.

#let said(sentence) = [#metadata((kind: "molecule", says: (sentence,)))#label("cnd-graph")]

// What an item of a reaction says: words, or the molecule of a drawing.
#let name(item) = {
  let is(mark) = type(item) == dictionary and item.at(mark, default: false)
  if is("__mol__") {
    let drawn = if type(item.spec) == str { ("SMILES ", item.spec) } else { name(item.spec) }
    if item.label == none { drawn } else { (item.label, " (") + drawn + (")",) }
  } else if type(item) == str {
    ("SMILES ", item)
  } else if type(item) == content {
    // A molecule drawn on its own says what it is.
    let own = item.fields().at("children", default: ()).filter(part => part.func() == metadata)
    let own = own.map(part => part.value).filter(value => type(value) == dictionary and "says" in value)
    if own.len() > 0 { own.first().says.first() } else { (item,) }
  } else { () }
}

#let over(..notes) = {
  let notes = notes.pos().filter(note => note.len() > 0)
  if notes.len() > 0 { (" (",) + notes.join(("; ",)) + (")",) } else { () }
}

// A formula in a reaction: said to it, not to the drawing.
#let formula(original, defaults, scope, written, ..args) = {
  [#metadata((says: ((written,),)))#label("cnd-formula")]
  original(written, ..args)
}

#let smiles(original, defaults, scope, written, ..args) = {
  if type(written) == str { said(("SMILES ", written)) }
  original(written, ..args)
}

#let reaction(original, defaults, scope, ..args) = {
  let arrow(step) = {
    let way = if step.kind.starts-with("equilibrium") { "⇌" } else { "→" }
    if step.dir == "left" { way = "←" }
    (" " + way,) + over(..(step.above, step.below).filter(note => note != none).map(name)) + (" ",)
  }
  let write(items) = {
    for item in items {
      if type(item) == str { name(item) } else if type(item) == content { (" ",) + name(item) + (" ",) } else if type(item) != dictionary { () } else if "__rxn_arrow__" in item { arrow(item) } else if "__bracket_group__" in item { (" [",) + write(item.items) + ("]",) } else { name(item) }
    }
  }
  said(write(args.pos()))
  original(..args)
}

#let cycle(original, defaults, scope, ..args) = {
  let items = args.pos()
  let species = items.filter(item => type(item) != dictionary or "__cycle_step__" not in item)
  if species.len() > 0 {
    let pieces = ("Cycle: ",)
    let waits = false
    for item in items + (species.first(),) {
      if type(item) == dictionary and "__cycle_step__" in item {
        let side(word, part) = if part == none { () } else { (word,) + name(part) }
        let label = if item.label == none { () } else { (item.label,) }
        pieces += (" →",) + over(label, side("in: ", item.into), side("out: ", item.out)) + (" ",)
        waits = false
      } else {
        if waits { pieces.push(" → ") }
        pieces += name(item)
        waits = true
      }
    }
    said(pieces)
  }
  original(..args)
}
