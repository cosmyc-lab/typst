#set document(title: "Graphs", author: "Jane Doe")

// What the adapter of a package that lays out DOT says beside its image.
#let picture = image(bytes("<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'><rect width='40' height='20'/></svg>"), format: "svg")
#let graph(source, ..given) = {
  [#metadata((dot: source.text, nodes: (), groups: (), edges: (), ..given.named()))#label("cnd-graph")]
  picture
}

#figure(caption: [Release], graph(```dot
strict digraph "G" { // the flow
  graph [rankdir=LR]; label="Flow"
  node [shape=box]
  a [label="Build\nstep"]; b; c [label="Ship \"it\""]; lone
  a -> {b c} [label="ok"]; b -> c [dir=both]; c -> a [arrowhead=tee, color="#ff0000"]
  a -> b /* again */
  subgraph cluster_x { label="Prod"; b; subgraph cluster_y { label="EU"; EU [shape=doublecircle] } }
  s [shape=point]; s -> a
}
```, nodes: (("b", [Test]),), groups: (("cluster_y", [Europe]),)))

#figure(caption: [Records], graph(```dot
digraph {
  node [shape=record]
  l [label="List|<h> head|<s> size"]
  n [label="{Animal|name: string\l|{age: int\lspeak()\l}}"]
  l:h -> n:w; n -> n [xlabel=next]
}
```))

#figure(caption: [Undirected], graph(```dot
graph { edge [taillabel=1, headlabel="*"]; a -- b -- c }
```, nodes: (("a", $x^2$), ("b", [Bee])), edges: (("a", "b", [bond]), ("b", "c", none))))

#figure(caption: [Rich], graph(```dot
digraph { a [label=<<b>Bold</b> <i>x</i>>]; b [label=<<table><tr><td>k</td><td>v</td></tr></table>>]; a:e -> b }
```))

#figure(caption: [Broken], graph(```dot
digraph { a -> }
```))
