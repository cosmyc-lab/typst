// alchemist: a molecule in one line, its bonds as "–", "=" and "≡" and its
// branches in parentheses. A corner no fragment names is a carbon.
#let skeletize(original, defaults, scope, ..args) = {
  import scope.package: cycle, double, single, triple
  let bond(link) = {
    let args = link
    for field in ("type", "draw", "links") { let _ = args.remove(field, default: none) }
    if double(..args).first().draw == link.draw { "=" } else if triple(..args).first().draw == link.draw { "≡" } else { "–" }
  }
  let write(body, open, ring: false) = {
    let said = ()
    // Whether a corner waits for its name.
    let open = open
    let first = true
    for part in body {
      if type(part) != dictionary or "type" not in part { continue }
      if part.type in ("link", "branch", "cycle") and open {
        if not (ring and first) { said.push("C") }
        open = false
      }
      // A "molecule", its atoms without their charge, before 0.1.10.
      if part.type in ("fragment", "molecule") {
        said += part.atoms.map(atom => if type(atom) == array { atom.first() } else { atom })
        open = false
      } else if part.type == "link" {
        said.push(bond(part))
        open = true
      } else if part.type == "branch" {
        said += ("(",) + write(part.body, false) + (")",)
      } else if part.type == "cycle" {
        said += (" (ring of " + str(part.faces) + ": ",) + write(part.body, true, ring: true) + (") ",)
      } else if part.type == "parenthesis" {
        said += (part.l,) + write(part.body, false) + (part.r, part.br)
      } else if part.type == "hide" {
        continue
      } else if part.type == "operator" {
        if open { said.push("C") }
        said += (" ", part.op, " ")
        open = false
      }
      first = false
    }
    if open and not ring { said.push("C") }
    said
  }
  let body = args.pos().at(0, default: args.named().at("body", default: ()))
  if type(body) == array {
    let begins = body.find(part => type(part) == dictionary)
    let said = write(body, begins != none and begins.at("type", default: none) == "link")
    if said.len() > 0 [#metadata((kind: "molecule", says: (("Structure: ",) + said,)))#label("cnd-graph")]
  }
  original(..args)
}
