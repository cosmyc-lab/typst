#set document(title: "Drawings", author: "Jane Doe")
#import "@local/fletcher:0.0.1": diagram

#figure(diagram[Kinase][Ras][$x'_1$], caption: [Heads])

#figure(diagram(mark: (pos: 1.0, tip: true, angle: 90deg))[MDM2][p53], caption: [Bar])

#figure(diagram(mark: (pos: 1.0, many: true, one: true, zero: false))[User][Order], caption: [Counts])

#figure(diagram(mark: (pos: 0.5, tip: none, rev: true, sharpness: 20deg))[Hole][Particle], caption: [Middle])

// Blocks and wires, as the adapter of a package that draws them says it.
#figure(caption: [Blocks], {
  [#metadata((
    vertices: (
      (key: "pc", text: "PC", kind: "block"),
      (key: "rom", text: "ROM", kind: "block"),
      (key: "g", text: "g1", kind: "gate-and"),
      (key: "io", text: "I/O", kind: "block"),
    ),
    nets: (
      (
        ends: ((vertex: "pc", port: "Q", side: "from"), (vertex: "rom", port: "A", side: "to")),
        text: "address",
        directed: true,
      ),
      (ends: ((vertex: "rom", port: "RD"), (vertex: "g", port: "in0")), text: none),
      (ends: ((vertex: "g", port: "out"),), text: "Z"),
      (ends: ((vertex: "g", port: "in1"),), text: none),
    ),
    groups: ((text: "Fetch", holds: ("pc", "rom")),),
  ))#label("cnd-graph")]
  rect[PC]
})
