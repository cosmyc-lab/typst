// quill: says what each column of a circuit does, in the order it is run.
#let quantum-circuit(original, defaults, scope, ..args) = {
  let of(gate) = repr(gate.draw-function)
  let placed = ()
  let (row, col) = (0, 0)
  for item in args.pos() {
    if type(item) in (str, content) and item != [\ ] {
      item = (content: item, x: auto, y: auto, draw-function: none, multi: none, data: none, labels: ())
    }
    if item == [\ ] {
      row += 1
      col = 0
    } else if type(item) == int {
      col += item
    } else if type(item) == dictionary and "draw-function" in item and "qc-instr" not in item {
      let (x, y) = (item.x, item.y)
      if x == auto {
        x = col
        if y == auto { col += 1 }
      }
      if y == auto { y = row }
      placed.push((x: x, y: y, gate: item))
    }
  }
  let qubits(rows) = {
    let rows = rows.dedup().sorted().map(row => str(row + 1))
    if rows.len() == 1 { "qubit " + rows.first() } else { "qubits " + rows.join(", ", last: " and ") }
  }
  let span(one) = {
    let n = if one.gate.multi == none { 1 } else { one.gate.multi.at("num-qubits", default: 1) }
    range(one.y, one.y + n)
  }
  let target(one) = {
    let t = if one.gate.multi == none { none } else { one.gate.multi.at("target", default: none) }
    if t in (none, 0) { one.y } else { one.y + t }
  }
  let sticks = placed.filter(one => of(one.gate) == "draw-lrstick")
  let side(which) = sticks.filter(one => one.gate.data.align == which).map(one => {
    let rows = span(one)
    (qubits(rows), if which == right { " start: " } else { " end: " }, one.gate.content)
  })
  let steps = ()
  let gates = placed.filter(one => of(one.gate) != "draw-lrstick").sorted(key: one => (one.x, one.y))
  for column in gates.map(one => one.x).dedup() {
    let left = gates.filter(one => one.x == column)
    while left.len() > 0 {
      // The gates a vertical wire ties to the first one.
      let (low, high) = (left.first().y, left.first().y)
      let group = ()
      let grown = true
      while grown {
        grown = false
        for one in left {
          let rows = span(one) + (target(one),)
          let small = of(one.gate) in ("draw-ctrl", "draw-targ", "draw-swap") or target(one) != one.y
          let met = rows.any(y => y >= low and y <= high) and (one == left.first() or small or group.any(other => target(other) in span(one)))
          if met and one not in group {
            group.push(one)
            (low, high) = (calc.min(low, ..rows), calc.max(high, ..rows))
            grown = true
          }
        }
      }
      left = left.filter(one => one not in group)
      let is(..names) = group.filter(one => of(one.gate) in names.pos())
      let controls = is("draw-ctrl").filter(one => one.gate.data.at("show-dot", default: true))
      let open = controls.filter(one => one.gate.data.at("open", default: false) == true)
      let closed = controls.filter(one => one not in open)
      let by = ()
      if closed.len() > 0 { by.push(" controlled by " + qubits(closed.map(one => one.y))) }
      if open.len() > 0 { by.push(" controlled by " + qubits(open.map(one => one.y)) + " being 0") }
      let by = by.join(" and ")
      let swaps = is("draw-swap")
      let done = ()
      if swaps.len() > 0 { done.push(("swap of ", qubits(swaps.map(one => one.y)))) }
      if is("draw-targ").len() > 0 { done.push(("X on ", qubits(is("draw-targ").map(one => one.y)))) }
      for one in is("draw-meter") {
        let into = if target(one) != one.y { " into wire " + str(target(one) + 1) }
        done.push(("measurement of ", qubits(span(one)), into))
      }
      for one in is("draw-permutation-gate") {
        let to = one.gate.data.qubits.map(q => str(one.y + q + 1)).join(", ")
        done.push(("permutation of ", qubits(span(one)), " to the places " + to))
      }
      for one in group {
        if of(one.gate) in ("draw-ctrl", "draw-targ", "draw-swap", "draw-meter", "draw-permutation-gate") { continue }
        let labels = one.gate.at("labels", default: ())
        if one.gate.content not in (none, [], auto) {
          done.push((one.gate.content, " on ", qubits(span(one))))
        } else if of(one.gate) == "(..) => .." and labels.len() > 0 {
          done.push(("phase ", labels.first().content, " on ", qubits(span(one))))
        }
      }
      if done.len() == 0 and controls.len() > 1 {
        done.push(("Z on ", qubits(controls.map(one => one.y)), " together"))
        by = none
      }
      steps += done.map(step => step + (by,))
    }
  }
  let said = side(right) + steps + side(left)
  if said.len() > 0 [#metadata((kind: "quantum circuit", says: said))#label("cnd-graph")]
  original(..args)
}
