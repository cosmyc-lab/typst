// circuiteria: which port of which element each wire joins.
#let seen = "cnd-blocks"
#let keep(..items) = (ctx => {
  ctx.insert(seen, ctx.at(seen, default: ()) + items.pos())
  (ctx: ctx)
},)

#let element(original, defaults, scope, ..args) = {
  let named = args.named()
  let ports = (:)
  let given = named.at("ports", default: (:))
  if type(given) == dictionary {
    for port in given.values().flatten() { ports.insert(port.id, port.at("name", default: port.id)) }
  }
  if scope.function == "multiplexer" {
    // Without names, they show their number in binary.
    let entries = named.at("entries", default: 2)
    if type(entries) == int {
      let bits = calc.ceil(calc.log(entries, base: 2))
      entries = range(entries).map(i => ("0" * bits + str(i, base: 2)).slice(-bits))
    }
    for (i, name) in entries.enumerate() { ports.insert("in" + str(i), name) }
  }
  if type(named.at("inverted", default: none)) == array {
    for port in named.inverted { ports.insert(port, port + ", inverted") }
  }
  let item = (
    what: "element",
    id: named.at("id", default: ""),
    kind: scope.function,
    name: named.at("name", default: none),
    ports: ports,
  )
  keep(item) + original(..args)
}

#let group(original, defaults, scope, ..args) = {
  let name = args.named().at("name", default: none)
  keep((what: "open", name: name)) + original(..args) + keep((what: "close"))
}

#let wire(original, defaults, scope, id, pts, ..args) = {
  let named = args.named()
  let name = named.at("name", default: none)
  let slice = named.at("slice", default: none)
  let text = if type(name) == array { name.filter(name => name != none).join(" → ") } else { name }
  if slice != none { text = [#text \[#slice.map(str).join(":")\]] }
  let item = (what: "wire", id: id, ends: pts, text: text, directed: named.at("directed", default: false))
  original(id, pts, ..args) + keep(item)
}

#let stub(original, defaults, scope, port, side, ..args) = {
  original(port, side, ..args) + keep((what: "stub", end: port, text: args.named().at("name", default: none)))
}

#let circuit(original, defaults, scope, body, ..args) = {
  import scope.package: wire as wires
  let near = 0.02
  let on(point, way) = way.windows(2).any(((a, b)) => {
    let (dx, dy) = (b.at(0) - a.at(0), b.at(1) - a.at(1))
    let long = dx * dx + dy * dy
    let (x, y) = (point.at(0) - a.at(0), point.at(1) - a.at(1))
    let t = if long == 0 { 0 } else { calc.clamp((x * dx + y * dy) / long, 0, 1) }
    calc.abs(t * dx - x) + calc.abs(t * dy - y) < near
  })
  let bends = ("start", "start2", "zig", "zag", "dodge-start", "guide-start", "center", "dodge-end", "guide-end", "end2", "end")
  let say(nodes, items) = {
    let elements = items.filter(item => item.what == "element" and item.id != "")
    let lines = items.filter(item => item.what == "wire")
    let way-of(line) = {
      let at = nodes.at(line.id).anchors
      let own = at(())
      bends.filter(bend => bend in own and (bend != "center" or "guide-start" in own)).map(bend => at(bend))
    }
    let ways = lines.map(way-of)
    let ports = nodes.pairs().filter(((name, node)) => "-port-" in name and "anchors" in node)
    let ports = ports.map(((name, node)) => (name, (node.anchors)("default")))
    // The terminal a point names, or the one it falls on.
    let end-of(end, at) = {
      let found = if type(end) == str and "-port-" in end { end.split(".").first() } else {
        let met = ports.find(port => on(at, (port.last(), port.last())))
        if met != none { met.first() }
      }
      if found != none {
        let (id, port) = found.split("-port-")
        let own = elements.find(element => element.id == id)
        if own != none { return (vertex: id, port: own.ports.at(port, default: port)) }
      }
      if type(end) == str {
        let id = end.split(".").first()
        if elements.any(element => element.id == id) { return (vertex: id, port: "") }
      }
    }
    // Wires that touch are one connection.
    let net = range(lines.len())
    for (i, a) in ways.enumerate() {
      for (j, b) in ways.enumerate().slice(i + 1) {
        if on(a.first(), b) or on(a.last(), b) or on(b.first(), a) or on(b.last(), a) {
          let (old, new) = (net.at(j), net.at(i))
          net = net.map(n => if n == old { new } else { n })
        }
      }
    }
    let nets = net.dedup().map(n => {
      let own = lines.enumerate().filter(((i, _)) => net.at(i) == n)
      let texts = own.map(((_, line)) => line.text).filter(text => text not in (none, "", []))
      let ends = own.map(((i, line)) => {
        let way = ways.at(i)
        let sides = (("from", line.ends.first(), way.first()), ("to", line.ends.last(), way.last()))
        sides.map(((side, end, at)) => {
          let end = end-of(end, at)
          if end != none { end + (side: side) }
        })
      })
      (
        ends: ends.flatten().filter(end => end != none),
        text: texts.map(text => [#text]).join[, ],
        directed: own.any(((_, line)) => line.directed),
      )
    })
    let stubs = items.filter(item => item.what == "stub" and item.text not in (none, "", [])).map(stub => {
      let at = nodes.at(stub.end.split(".").first(), default: none)
      let end = end-of(stub.end, if at != none and "anchors" in at { (at.anchors)("default") } else { (0, 0) })
      (ends: if end == none { () } else { (end,) }, text: stub.text)
    })
    let groups = ()
    let open = ()
    for item in items {
      if item.what == "open" { open.push((text: item.name, holds: ())) }
      if item.what == "element" { open = open.map(group => (..group, holds: group.holds + (item.id,))) }
      if item.what == "close" { groups.push(open.pop()) }
    }
    (
      vertices: elements.map(element => (
        key: element.id,
        text: if element.name in (none, "", []) { element.id } else { element.name },
        kind: element.kind,
      )),
      nets: nets + stubs,
      groups: groups.filter(group => group.text != none),
    )
  }
  let last(ctx) = {
    let items = ctx.at(seen, default: ())
    if items.len() == 0 { return (ctx: ctx) }
    let said = [#metadata(say(ctx.nodes, items))#label("cnd-graph")]
    (wires.draw.floating(wires.draw.content((0, 0), said)).first())(ctx)
  }
  original({ body; (last,) }, ..args)
}
