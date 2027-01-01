// flowchastic: the steps, choices and loops of a flowchart, as the program
// it is drawn from.
#let flowchart(original, defaults, scope, code, ..args) = {
  let step(one) = if type(one) == str { (one.replace(regex("\s*<-\s*"), " ← "),) } else if one == none { () } else { (one,) }
  let told(one) = {
    if type(one) == array {
      let all = one.map(told).filter(part => part.len() > 0)
      return if all.len() > 0 { all.join(("; ",)) } else { () }
    }
    if type(one) != dictionary { return step(one) }
    let part(name) = (" (",) + told(one.at(name, default: ())) + (")",)
    if "if" in one {
      ("if ",) + step(one.at("if")) + part("then") + if "else" in one { (" else",) + part("else") } else { () }
    } else if "do" in one {
      ("do",) + part("do") + (" while ",) + step(one.at("while"))
    } else {
      ("while ",) + step(one.at("while")) + part("loop")
    }
  }
  [#metadata((says: (told(code),)))#label("cnd-graph")]
  [#metadata("quiet")#label("cnd-scope")]
  original(code, ..args)
  [#metadata("end")#label("cnd-scope")]
}
