// zap and its fork ohmage: follows the terminals of its symbols and the ends of its wires.
// Each function is told apart by its name; `scope` holds the names its
// package module gives it, `cetz` among them.

#let seen = "cnd-circuit"

// Keep something in the canvas: its shared state outlives every group.
#let keep(ctx, item) = {
  if "shared-state" not in ctx { return (ctx: ctx) }
  let all = ctx.shared-state.at(seen, default: (inside: 0, items: ()))
  if type(item) == int { all.inside += item } else if all.inside == 0 { all.items.push(item) }
  ctx.shared-state.insert(seen, all)
  (ctx: ctx)
}

#let place-of(scope, ctx, point) = {
  let (x, y, ..) = (scope.cetz.matrix.mul4x4-vec3)(ctx.transform, point)
  (x, y)
}

// A symbol drawn in one of its forms: the form says more than the symbol,
// and the function that was called more than those it calls.
#let kind(original, defaults, scope, ..args) = {
  let note(change) = ctx => {
    if "shared-state" in ctx {
      ctx.shared-state.insert("cnd-forms", change(ctx.shared-state.at("cnd-forms", default: ())))
    }
    (ctx: ctx)
  }
  (note(forms => forms + (scope.function,)),) + original(..args) + (note(forms => forms.slice(0, -1)),)
}

#let symbol(original, defaults, scope, uid, name, ..args) = {
  let resolve = scope.cetz.coordinate.resolve
  let before(ctx) = {
    let (_, ..points) = resolve(ctx, ..args.pos())
    let item = (
      what: "symbol",
      kind: uid,
      form: ctx.at("shared-state", default: (:)).at("cnd-forms", default: ()).at(0, default: none),
      name: name,
      text: args.named().at("label", default: none),
      ports: points.map(point => ("", place-of(scope, ctx, point))),
    )
    let (ctx,) = keep(ctx, item)
    keep(ctx, 1)
  }
  let after(ctx) = {
    let (ctx,) = keep(ctx, -1)
    let all = ctx.shared-state.at(seen, default: (inside: 1))
    let node = ctx.nodes.at(name, default: none)
    if all.inside > 0 or node == none or "anchors" not in node { return (ctx: ctx) }
    let names = (node.anchors)(()).filter(port => type(port) == str and "." not in port)
    let ports = names.map(port => (port, place-of(scope, ctx, resolve(ctx, name + "." + port).at(1))))
    if args.pos().len() == 2 {
      all.items.last().ports = ports.filter(port => port.first() in ("in", "out"))
    } else {
      all.items.last().ports += ports
    }
    ctx.shared-state.insert(seen, all)
    (ctx: ctx)
  }
  (before,) + original(uid, name, ..args) + (after,)
}

#let wire(original, defaults, scope, ..args) = {
  let shape = args.named().at("shape", default: "direct")
  let axis = args.named().at("axis", default: "x")
  let ratio = args.named().at("ratio", default: 50%)
  let before(ctx) = {
    let (_, ..points) = (scope.cetz.coordinate.resolve)(ctx, ..args.pos())
    let way = (points.first(),)
    for (a, b) in points.windows(2) {
      if shape == "zigzag" {
        let part = if type(ratio) == std.ratio { ratio / 100% } else { 0.5 }
        let at(i) = a.at(i) + (b.at(i) - a.at(i)) * part
        way += if axis == "x" { ((at(0), a.at(1), 0), (at(0), b.at(1), 0)) } else { ((a.at(0), at(1), 0), (b.at(0), at(1), 0)) }
      }
      way.push(b)
    }
    let named = args.pos().filter(point => type(point) == str)
    keep(ctx, (what: "wire", named: named, way: way.map(point => place-of(scope, ctx, point))))
  }
  (before,) + original(..args)
}

#let circuit(original, defaults, scope, drawing, ..args) = {
  let near = 0.02
  let on(point, way) = {
    let (x, y) = point
    if way.len() == 1 { return calc.abs(way.first().at(0) - x) + calc.abs(way.first().at(1) - y) < near }
    way.windows(2).any(((a, b)) => {
      let (dx, dy) = (b.at(0) - a.at(0), b.at(1) - a.at(1))
      let long = dx * dx + dy * dy
      let t = if long == 0 { 0 } else { calc.clamp(((x - a.at(0)) * dx + (y - a.at(1)) * dy) / long, 0, 1) }
      calc.abs(a.at(0) + t * dx - x) + calc.abs(a.at(1) + t * dy - y) < near
    })
  }
  let say(items) = {
    let symbols = items.filter(item => item.what == "symbol")
    let wires = items.filter(item => item.what == "wire")
    let named = wires.map(item => item.named)
    let wires = wires.map(item => item.way)
    // What touches is one net: `net` holds the number of each wire's.
    let net = range(wires.len())
    let join(net, a, b) = net.map(n => if n == a { b } else { n })
    for (i, a) in wires.enumerate() {
      for (j, b) in wires.enumerate().slice(i + 1) {
        if on(a.first(), b) or on(a.last(), b) or on(b.first(), a) or on(b.last(), a) {
          net = join(net, net.at(i), net.at(j))
        }
      }
    }
    let nets = (:)
    // Terminals that touch each other without a wire make a net of theirs.
    let loose = ()
    let sides = ("north", "south", "east", "west", "north-east", "north-west", "south-east", "south-west", "center", "default", "start", "end", "mid", "")
    let inner = ("symbol", "bounds", "shape", "circle", "label", "line")
    let names = symbols.map(symbol => symbol.name)
    for (i, symbol) in symbols.enumerate() {
      let said = ()
      // A side of the symbol is a terminal only where no named one is.
      for (port, at) in symbol.ports.filter(port => port.first() not in names + inner).sorted(key: port => if port.first() in sides { 1 } else { 0 }) {
        if said.any(other => on(at, (other,))) { continue }
        // A wire tied by name to one terminal of a symbol only passes over
        // its others.
        let j = wires.enumerate().position(((j, way)) => {
          let own = named.at(j).filter(point => point.starts-with(symbol.name + "."))
          on(at, way) and (own.len() == 0 or symbol.name + "." + port in own)
        })
        let entry = (vertex: str(i), port: if port in sides { "" } else { port })
        if j != none {
          let key = str(net.at(j))
          nets.insert(key, nets.at(key, default: ()) + (entry,))
          said.push(at)
        } else {
          loose.push((at: at, entry: entry))
        }
      }
    }
    for (i, one) in loose.enumerate() {
      let met = loose.filter(other => on(one.at, (other.at,)))
      if met.map(other => other.entry.vertex).dedup().len() > 1 and met.first() == one {
        nets.insert("loose" + str(i), met.map(other => other.entry))
      }
    }
    (
      kind: "circuit",
      vertices: symbols.enumerate().map(((i, symbol)) => {
        let label = symbol.text
        if type(label) == dictionary { label = label.at("content", default: none) }
        (key: str(i), text: symbol.name, kind: symbol.kind, form: symbol.form, note: label)
      }),
      nets: nets.values().filter(net => net.map(entry => entry.vertex).dedup().len() > 1),
    )
  }
  let last(ctx) = {
    let items = ctx.at("shared-state", default: (:)).at(seen, default: (items: ())).items
    if items.len() == 0 { return (ctx: ctx) }
    let shown = scope.cetz.draw.floating(scope.cetz.draw.content((0, 0), [#metadata(say(items))#label("cnd-graph")]))
    shown.first()(ctx)
  }
  original({ drawing; (last,) }, ..args)
}
