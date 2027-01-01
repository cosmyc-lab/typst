// fletcher: hands the nodes and edges it has placed to its `render` option.
#let diagram(original, defaults, scope, ..args) = {
  let shown = args.named().at("render", default: defaults.render)
  let near(a, b) = calc.abs(a.at(0) - b.at(0)) + calc.abs(a.at(1) - b.at(1))
  original(..args, render: (grid, all-nodes, all-edges, options) => {
    // What `fletcher.hide` keeps for its place only: it changes what is to be
    // drawn, whatever that is.
    let seen(item) = (item.at("post", default: it => it))((none,)) == (none,)
    let (nodes, edges) = (all-nodes.filter(seen), all-edges.filter(seen))
    // Where every place is a length, the one on the grid is not a number, and
    // such a node is not even equal to itself.
    let nodes = nodes.map(node => node + (pos: (xyz: node.pos.xyz)))
    let name-of(node) = node.at("name", default: none)
    let is-blank(node) = node.label in (none, [], [])
    // A text without an outline that no edge ends in is about what it is set
    // against: a place of a Petri net drawn as a mere circle has its name over
    // it, a frame has its title in it.
    let holds(node, vertex) = range(2).all(i => calc.abs(vertex.at(i) - node.pos.xyz.at(i)) <= node.size.at(i) / 2 + 1pt)
    let tips = edges.map(edge => (edge.final-vertices.first(), edge.final-vertices.last())).sum(default: ())
    let is-shape(node) = node.at("fill", default: none) != none or (node.stroke != none and stroke(node.stroke).thickness != 0pt)
    let notes = nodes.filter(node => node.enclose.len() == 0 and not is-blank(node) and not is-shape(node) and not tips.any(tip => holds(node, tip)))
    let is-mark(node) = repr(node.label).clusters().len() < 60 and repr(node.label).contains(regex("[•●∙·]"))
    // How far a text is over, under or beside a node, when it is.
    let off(note, node) = {
      let far = range(2).map(i => calc.abs(note.pos.xyz.at(i) - node.pos.xyz.at(i)))
      let gap(i) = far.at(i) - (note.size.at(i) + node.size.at(i)) / 2
      if far.at(0) < 1pt { gap(1) } else if far.at(1) < 1pt { gap(0) } else { 100pt }
    }
    let noted = ()
    for note in notes {
      let shapes = nodes.filter(node => node.enclose.len() == 0 and is-shape(node))
      let closest = shapes.sorted(key: node => calc.abs(off(note, node))).at(0, default: none)
      if closest != none and calc.abs(off(note, closest)) < 12pt {
        noted.push((note: note, node: closest, far: calc.abs(off(note, closest))))
      }
    }
    noted = noted.sorted(key: pair => pair.far)
    let is-unnamed(node) = is-shape(node) and (is-blank(node) or is-mark(node))
    let name-over(node) = if node.enclose.len() == 0 and is-unnamed(node) { noted.find(pair => pair.node == node) }
    let is-name(pair) = name-over(pair.node) == pair
    let names = noted.filter(is-name)
    let named = nodes.filter(node => node.enclose.len() == 0 and not names.any(pair => pair.note == node) and (not is-blank(node) or name-over(node) != none))
    let named = named.map(node => {
      let over = name-over(node)
      if over == none { node } else { node + (text: over.note.label) }
    })
    // One that shows no text, or whose shape draws it, goes by the name its
    // author gave it.
    named += nodes.filter(node => node.enclose.len() == 0 and is-blank(node) and name-over(node) == none and name-of(node) != none).map(node => node + (text: str(name-of(node))))
    // One drawn twice at the same place is one.
    let same(a, b) = a.label == b.label and near(a.pos.xyz, b.pos.xyz) < 1pt
    let named = named.enumerate().filter(((i, node)) => not named.slice(0, i).any(other => same(node, other))).map(array.last)
    let inside(node, group) = {
      let (x, y) = group.pos.xyz.slice(0, 2)
      let (w, h) = group.size
      (
        calc.abs(node.pos.xyz.at(0) - x) <= w / 2 and calc.abs(node.pos.xyz.at(1) - y) <= h / 2
      )
    }
    // One laid over places where no node stands is a node as any other.
    let is-group(node) = node.enclose.len() > 0 and (is-blank(node) or named.any(other => inside(other, node)))
    let groups = nodes.filter(is-group)
    let named = named + nodes.filter(node => node.enclose.len() > 0 and not is-group(node))
    // The lone text in a frame without a name, among nodes that are tied.
    let title(group) = {
      let own = notes.filter(note => inside(note, group) and not names.any(pair => pair.note == note))
      let others = named.filter(node => inside(node, group) and node not in own)
      let nested = groups.any(other => other != group and inside(other, group) and own.any(note => inside(note, other)))
      if is-blank(group) and own.len() == 1 and others.len() > 0 and not nested { own.first() }
    }
    let titles = groups.map(title)
    let groups = groups.zip(titles).map(((group, title)) => if title == none { group } else { group + (text: title.label) })
    // Any other text beside a node says something more of it, if it is a word.
    let is-word(note) = repr(note.label).contains(regex("\\[[^\\]]*[\\p{L}\\d]"))
    let more = noted.filter(pair => not is-unnamed(pair.node) and pair.note not in titles and is-word(pair.note))
    let named = named.filter(node => node not in titles and not more.any(pair => pair.note == node))
    let key(node) = str(nodes.position(other => other.pos == node.pos and name-of(other) == name-of(node) and other.label == node.label))
    // The node an edge ends in: the closest by the grid of the diagram.
    let at(vertex) = {
      let inside = named.filter(node => {
        let (x, y) = node.pos.xyz.slice(0, 2)
        let (w, h) = node.size
        calc.abs(vertex.at(0) - x) <= w / 2 + 1pt and calc.abs(vertex.at(1) - y) <= h / 2 + 1pt
      })
      if inside.len() > 0 { return key(inside.sorted(key: node => near(vertex, node.pos.xyz)).first()) }
      // Or the smallest group with a name, on its edge.
      let around = groups.filter(group => ("text" in group or not is-blank(group)) and {
        let (x, y) = group.pos.xyz.slice(0, 2)
        let (w, h) = group.size
        calc.abs(vertex.at(0) - x) <= w / 2 + 1pt and calc.abs(vertex.at(1) - y) <= h / 2 + 1pt
      })
      if around.len() > 0 { key(around.sorted(key: group => group.size.at(0) + group.size.at(1)).first()) }
    }
    // The same, or the group an end is given by its name: among places given
    // by lengths, the package has it end at one of the nodes the group holds.
    let ends-of(edge) = {
      let given = edge.at("vertices", default: ())
      let said = if given.len() > 1 { (given.first(), given.last()) } else { (none, none) }
      said.zip((edge.final-vertices.first(), edge.final-vertices.last())).map(((name, vertex)) => {
        let is-it(node) = type(name) == label and name-of(node) == name
        let found = groups.filter(group => "text" in group or not is-blank(group)).find(is-it)
        if found != none { key(found) } else { at(vertex) }
      })
    }
    // Whether an edge leaves from another one, or ends in it.
    let on(point, (a, b)) = {
      let (x, y) = (b.at(0) - a.at(0), b.at(1) - a.at(1))
      let long = calc.max(calc.abs(x), calc.abs(y))
      let along = if calc.abs(x) == long { (point.at(0) - a.at(0)) / 1pt * (x / 1pt) } else { (point.at(1) - a.at(1)) / 1pt * (y / 1pt) }
      let share = if long > 0pt { along / calc.pow(long / 1pt, 2) } else { 0 }
      share >= 0 and share <= 1 and near(point, (a.at(0) + x * share, a.at(1) + y * share)) < 1pt
    }
    let branches(edge) = ends-of(edge).zip((edge.final-vertices.first(), edge.final-vertices.last())).any(((found, end)) => {
      found == none and edges.any(other => other != edge and other.final-vertices.windows(2).any(line => on(end, line)))
    })
    // A mark is resolved by now and has lost its name: what it is made of
    // says which it is.
    let mark-of(mark) = {
      let has(field) = field in mark
      let kind = if has("many") {
        "count"
      } else if mark.at("tip", default: true) == false {
        "tail"
      } else if has("stealth") and mark.stealth < 0 {
        "diamond"
      } else if has("sharpness") or has("stealth") {
        "head"
      } else if mark.at("angle", default: 0deg) == 90deg and not has("fill") {
        "bar"
      }
      let count = if kind == "count" {
        let least = if mark.zero { "0" } else if mark.one or not mark.many { "1" }
        let most = if mark.many { "n" } else { "1" }
        if least in (none, most) { most } else { least + ".." + most }
      }
      (pos: mark.at("pos", default: none), kind: kind, count: count)
    }
    // An arrow in the middle of a line points as one at its end does.
    let marks-of(edge) = {
      let marks = edge.marks.map(mark-of)
      let middle = edge.marks.zip(marks).filter(((_, said)) => said.kind == "head" and said.pos not in (0, 1))
      let sides = middle.map(((mark, _)) => if mark.at("rev", default: false) { 0 } else { 1 }).dedup()
      if sides.len() != 1 { return marks }
      let side = sides.first()
      // What an end says itself stands.
      let is-said(mark) = mark.pos in (0, 1) and (mark.kind == "head" or (mark.pos == side and mark.kind in ("bar", "count")))
      if marks.any(is-said) { return marks }
      marks.filter(mark => mark.pos != side) + ((pos: side, kind: "head", count: none),)
    }
    let outlines(node) = if type(node.extrude) == array { node.extrude.dedup().len() } else { 1 }
    let ends = edges.map(ends-of).flatten()
    let tied = groups.filter(group => ("text" in group or not is-blank(group)) and key(group) in ends)
    let said = (
      vertices: (named + tied).map(node => (
        key: key(node),
        text: node.at("text", default: node.label),
        double: outlines(node) > 1 and node.stroke != none,
      )),
      edges: edges.filter(edge => not edge.is-crossing-background).map(edge => (
        "from": ends-of(edge).first(),
        "to": ends-of(edge).last(),
        text: edge.label,
        branch: branches(edge),
        marks: marks-of(edge),
      )),
      groups: groups.map(group => (text: group.at("text", default: group.label), holds: named.filter(node => inside(node, group)).map(key))),
      says: names.filter(pair => not is-blank(pair.node)).map(pair => (pair.node.label, " in ", pair.note.label)) + more.map(pair => (pair.node.label, ": ", pair.note.label)),
    )
    [#metadata(said)#label("cnd-graph")]
    shown(grid, all-nodes, all-edges, options)
  })
}
