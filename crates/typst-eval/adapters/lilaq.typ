// lilaq: the data of each diagram, as it was given.
#let scope-mark(value) = [#metadata(value)#label("cnd-scope")]

// What draws a series remembers what it was, and the data it was given.
#let series(original, defaults, scope, ..args) = {
  let drawn = original(..args)
  if type(drawn) == dictionary { drawn.insert("cnd", (kind: scope.function, given: args.pos(), named: args.named())) }
  drawn
}

// What is placed on a diagram is read as it is drawn.
#let placed(original, defaults, scope, x, y, body, ..args) = {
  let drawn = original(x, y, [#scope-mark("read")#body#scope-mark("end")], ..args)
  drawn.insert("cnd", (kind: "place", given: (x, y, body), named: args.named()))
  drawn
}

#let diagram(original, defaults, scope, it) = {
  let fields = scope.e.fields
  // A label may be an element that holds its text.
  let words(label) = {
    if type(label) == dictionary { return label.at("body", default: none) }
    if type(label) != content or label.func() == std.math.equation { return label }
    let own = fields(label)
    if type(own) == dictionary { own.at("body", default: label) } else { label }
  }
  let scale(given) = if type(given) == dictionary { given.at("name", default: none) } else if type(given) == str { given }
  // The names an author wrote under an axis.
  let ticks(axis) = {
    let given = if type(axis) == dictionary { axis.at("ticks", default: ()) } else { () }
    if type(given) == dictionary and "labels" in given { given = given.ticks.zip(given.labels) }
    if type(given) == array { given.filter(tick => type(tick) == array and tick.len() == 2) } else { () }
  }
  let axis(which) = {
    let own = it.at(which + "axis", default: none)
    let own = if type(own) == dictionary { own } else { (:) }
    let given = own.at("scale", default: auto)
    (
      text: words(own.at("label", default: it.at(which + "label", default: none))),
      scale: scale(if given == auto { it.at(which + "scale", default: auto) } else { given }),
      lim: own.at("lim", default: it.at(which + "lim", default: auto)),
      ticks: ticks(own),
    )
  }
  let cycle = it.at("cycle", default: ())
  let turn = 0
  let all = ()
  let axes = ()
  for child in it.children {
    if type(child) != dictionary { continue }
    if child.at("type", default: "") != "axis" {
      all.push((child, none))
      continue
    }
    let own = (kind: child.kind, text: words(child.label))
    if child.plots.len() == 0 { axes.push(own) }
    for plot in child.plots { all.push((plot, own)) }
  }
  let said = ()
  for (plot, on) in all {
    let style = plot.at("style", default: (:))
    let color = style.at("color", default: style.at("fill", default: auto))
    if type(plot.at("color", default: none)) == std.color { color = plot.color }
    if not plot.at("ignores-cycle", default: true) {
      if color == auto and type(cycle) == array and cycle.len() > 0 { color = cycle.at(calc.rem(turn, cycle.len())) }
      turn += 1
    }
    let own = plot.at("cnd", default: (kind: "", given: (), named: (:)))
    let given(i, name) = {
      let first = own.given.at(i, default: own.named.at(name, default: none))
      if type(first) == array { first } else { plot.at(name, default: first) }
    }
    let one = (
      kind: own.kind,
      text: plot.at("label", default: none),
      color: if type(color) == std.color { color.to-hex() },
      on: on,
      x: given(0, "x"),
      y: given(1, "y"),
    )
    if own.kind in ("plot", "scatter") {
      one.points = own.kind == "scatter" or style.at("stroke", default: auto) == none
      one += (xerr: plot.at("xerr", default: none), yerr: plot.at("yerr", default: none))
      for name in ("size", "color") {
        let value = own.named.at(name, default: none)
        if type(value) == array and value.all(v => type(v) in (int, float)) { one.insert("by-" + name, value) }
      }
    } else if own.kind in ("bar", "hbar", "stem", "hstem") {
      one.base = plot.at("base", default: 0)
      one.width = plot.at("width", default: none)
    } else if own.kind == "fill-between" {
      one += (y: plot.y1, y2: plot.at("y2", default: none))
    } else if own.kind in ("boxplot", "hboxplot") {
      one += (x: plot.at("x", default: plot.at("y", default: ())), boxes: plot.statistics)
      if own.kind == "hboxplot" { one.x = plot.at("y", default: one.x) }
    } else if own.kind in ("violin", "hviolin") {
      one += (x: plot.at("x", default: ()), boxes: plot.data.map(data => data.boxplot-statistics), violin: true)
      if own.kind == "hviolin" { one.x = plot.at("y", default: one.x) }
    } else if own.kind in ("colormesh", "contour") {
      let z = plot.z
      one += (x: own.given.at(0), y: own.given.at(1), z: if type(z) == array { z }, levels: plot.at("levels", default: none))
    } else if own.kind == "quiver" {
      one += (x: plot.x, y: plot.y, z: plot.directions)
    } else if own.kind in ("hlines", "vlines") {
      one += (x: own.given, min: plot.at("min", default: auto), max: plot.at("max", default: auto))
    } else if own.kind in ("rect", "ellipse", "line", "place", "path") {
      one += (given: own.given, named: own.named)
    }
    said.push(one)
  }
  // A series of another package: only the page shows it.
  if said.any(one => one.kind == "") { return original(it) }
  // The scale of the colors of another diagram.
  let bar = said.len() > 0 and said.all(one => one.kind in ("rect", "hlines", "vlines") and one.text == none) and (it.at("xaxis", default: none) == (ticks: none) or it.at("yaxis", default: none) == (ticks: none))
  [#metadata((chart: (
    title: words(it.at("title", default: none)),
    x: axis("x"),
    y: axis("y"),
    axes: axes,
    series: said,
    scale: bar,
  )))#label("cnd-graph")]
  scope-mark("quiet")
  original(it)
  scope-mark("end")
}
