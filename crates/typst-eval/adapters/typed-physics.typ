// typed-physics: a mechanics problem as it was stated, the bodies, what they
// rest on and what pushes them.
#let scene(original, defaults, scope, s, ..args) = {
  let quantity(q) = {
    if type(q) != dictionary { return () }
    let symbol = q.at("symbol", default: none)
    let value = q.at("substituted", default: auto)
    if value == auto { value = q.at("value", default: none) }
    if value == none { (symbol,) } else if symbol == none { ([#value],) } else { (symbol, " = ", [#value]) }
  }
  let toward(angle) = {
    let turned = calc.rem(angle.deg() + 720, 360)
    if turned < 1 or turned > 359 { "to the right" } else if calc.abs(turned - 90) < 1 { "upward" } else if calc.abs(turned - 180) < 1 { "to the left" } else if calc.abs(turned - 270) < 1 { "downward" } else if turned < 90 { "up to the right" } else if turned < 180 { "up to the left" } else if turned < 270 { "down to the left" } else { "down to the right" }
  }
  let said = ()
  for name in s.at("surface-order", default: ()) {
    let surface = s.surfaces.at(name)
    let what = (surface.kind + " " + name,)
    if surface.kind == "ramp" {
      what += (" inclined at ",) + quantity(surface.inclination-quantity)
    }
    said.push(what)
  }
  for name in s.at("body-order", default: ()) {
    let body = s.bodies.at(name)
    let shape = body.at("shape", default: "body")
    let what = (shape + " " + name,)
    if body.at("mass", default: none) != none { what += (" (",) + quantity(body.mass) + (")",) }
    let support = body.at("support", default: none)
    let hangs = body.at("hangs-from", default: none)
    if type(support) == str { what.push(" rests on " + support) }
    if type(hangs) == str { what.push(" hangs from " + hangs) }
    said.push(what)
    for load in body.at("loads", default: ()) {
      let along = if support in s.surfaces and calc.abs(load.inclination.deg() - body.inclination.deg()) < 1 and body.inclination != 0deg { ", along " + support }
      said.push(("force ",) + quantity(load.magnitude) + (" on " + name + ", " + toward(load.inclination), along))
    }
  }
  for rope in s.at("connectors", default: ()) {
    let ends = ("from", "to").map(end => rope.at(end, default: none))
    if ends.all(end => type(end) == str) {
      said.push((rope.at("kind", default: "rope") + " from " + ends.first() + " to " + ends.last(),))
    }
  }
  if said.len() > 0 [#metadata((kind: "mechanics", says: said))#label("cnd-graph")]
  original(s, ..args)
}
