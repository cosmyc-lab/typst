// Headings, captions, terms and inline boxes read as the page shows them:
// a reference renders its supplement and number, a `context` block its
// value, a text show rule its replacement, a footnote its marker. The
// heading's numbering and the caption's supplement and number are no part
// of the text.
#set document(title: "Label texts as rendered", author: "typst-cnd tests")
#set heading(numbering: "1.")

= Intro <intro>

== See @intro for more <see>

== Noted#footnote[A note in a heading.] <noted>

#let st = state("t", "X")
#figure(rect[x], caption: context [Caption via #st.get()]) <ctx>

#figure(rect[y], caption: [Cap with note#footnote[A note in a caption.] and @intro]) <cap>

#[
  #set figure.caption(separator: [ --- ])
  #figure(rect[z], caption: [Custom separator], supplement: [Fig.]) <sep>
]

/ Term#footnote[A note in a term.]: The description.

#block[Texte #box[boxed @intro] fin.]

// A custom show rule lays a label out with pieces of its own: the text is
// what the authored content gave. Under such a rule, a text show rule that
// replaces the first authored word is trimmed with the decoration (the
// known limit).
#[
  #show heading.where(level: 3): it => block[§ #counter(heading).display() -- #it.body ¶]
  #show figure.caption: it => [-- #it.body (#it.counter.display(it.numbering)) --]
  #show "LEAD": [Lead Corp]

  === Decorated #emph[heading] @intro <decorated>

  === LEAD words <limit>

  #figure(rect[w], caption: [Decorated caption]) <deco-cap>

  #figure(rect[v], caption: [Inline noted#footnote[A note in an inline caption.] and @intro]) <inline-cap>
]

// Unnumbered labels under a custom rule: the body alone.
#[
  #show figure.caption: it => [-- #it.body --]
  #show heading: it => block[§ #it.body ¶]

  #figure(rect[u], caption: [Plain unnumbered], numbering: none) <unnum-cap>

  #heading(numbering: none)[Plain unnumbered heading] <unnum-head>
]

// A block quote a show rule lays out in a boxed grid, its attribution
// written after a dash with no space.
#[
  #show quote.where(block: true): it => box(width: 100%, grid(columns: 1, it.body, [---#it.attribution]))

  #quote(block: true, attribution: [Ada about @intro])[Boxed quote body.]
]

#show "ACME": [Acme Corp]

== About ACME <acme>

// Under Typst's own heading rule, a replaced first word stays too.
== ACME first <acme-first>

// A paragraph of a label holding only a replacement stays under Typst's
// own rule.
#figure(rect[p], caption: [First part #parbreak() ACME]) <two-part>

// Under a decorating rule, a replacement touching the authored text stays
// with it; a decoration made only of a text rule's output is kept (the
// known limit).
#[
  #show heading.where(level: 3): it => block[§ #it.body ¶]
  #show heading.where(level: 4): it => block[SEC #it.body]
  #show "SEC": [Sec.]

  === ACME first <deco-acme-first>

  === About ACME <deco-acme-last>

  ==== Limit body <deco-limit>
]

// A replacement that ends in a space, next to the decoration: an accepted
// limit (see the test).
#[
  #show heading.where(level: 5): it => block[SPACED #it.body ¶]
  #show "SPACED": [Spaced. ]

  ===== Spaced body <deco-spaced>
]

/ ACME: A term replaced whole by a text show rule.
