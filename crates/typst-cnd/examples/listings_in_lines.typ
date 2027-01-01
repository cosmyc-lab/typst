#set document(title: "Listings", author: "CND")
#let code(content, grids: true) = block(width: 100%, fill: luma(230), {
  show raw.line: it => {
    let body = par(hanging-indent: 1em, it.body)
    box(width: 100%, if grids { grid(columns: (1em, 1fr), str(it.number), body) } else { body })
  }
  raw(lang: content.lang, content.text)
})
#let src = ```rust
fn main() {
  println!("one");
}
```
#figure(code(src), caption: [Numbered], kind: "listing", supplement: [Listing])

#figure(code(src, grids: false), caption: [Plain], kind: "listing", supplement: [Listing])

Outside:
#code(src)

After.

In a line: #raw("a = 1\nb = 2") is code.
