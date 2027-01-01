// A manual that runs the code it shows: the show rule prints the listing,
// then what the code makes.
#set document(title: "Code with its output", author: "A. Author")
#show raw.where(lang: "example"): it => {
  block(fill: luma(240), inset: 5pt, raw(it.text, lang: "typ", block: true))
  block(stroke: 1pt, inset: 5pt, eval(it.text, mode: "markup"))
}
#show raw.where(lang: "run"): it => {
  block(fill: luma(240), it)
  [Answer of the program: *42* degrees.]
}
#show raw.where(lang: "numbered"): it => grid(
  columns: 2,
  ..it.lines.map(line => ([#line.number], line.body)).flatten()
)

Before the first listing.

```example
- Alpha made
- Beta made

Go to #link("https://example.org")[the site].
```

```run
print(6 * 7)
```

```numbered
let first = 1
let second = 2
```

After the last listing.
