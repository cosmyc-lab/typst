#set document(title: "Panels and prose", author: "CND")
// A panel of figures is no drawing, whatever is placed in one of them.
#figure(
  grid(
    columns: 2,
    figure(block[```rust
fn main() {}
```#place(top + right, box(fill: aqua)[rust])], kind: raw, supplement: [Listing], caption: [Code]),
    figure(table(columns: 2, [store], [city], [Coop], [Oslo]), caption: [Stores]),
  ),
  caption: [Both],
)

// Nor is a sentence with a word lit.
#figure(
  kind: "definition",
  supplement: [Definition],
  block(stroke: 1pt, inset: 1em, align(left)[A number is called #highlight[prime] when nothing divides it.]),
)
