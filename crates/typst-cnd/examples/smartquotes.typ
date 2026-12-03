// A smart quote is written in a text as the page shows it: the quote the
// language, region, nesting and `smartquote` settings give, not a straight
// one.
#set document(title: "Smart quotes", author: "typst-cnd")
#set text(lang: "en")

#outline()

= Smart quotes

English: she said "hello" and it's 'fine', "outer 'inner' outer" at 5'.

#[
  #set text(lang: "fr")
  Français : elle dit "bonjour" et l'autre *"mot"* ici.
]

#[
  #set text(lang: "de")
  Deutsch: er sagte "Hallo" und 'ja'.
]

#[
  #set text(lang: "de", region: "CH")
  Schweiz: er sagte "Hallo" und 'ja'.
]

#[
  #set smartquote(enabled: false)
  Disabled: she said "dumb" and it's plain.
]

#[
  #set smartquote(quotes: "()")
  Custom: she said "custom" here.
]

#[
  #set smartquote(quotes: (single: ("[[", "]]"), double: auto))
  Mixed: 'single' and "double".
]

#[
  #set text(lang: "fr")
  #set smartquote(alternative: true)
  Alternative: elle dit "bonjour".
]

A caption-less figure follows with a footnote.#footnote[Note: it's "quoted".]

// A function laid out in several texts: each reads its own quotes.
#let q(x) = ["#x"]
#let s(x) = ['#x']

Reuse-en: #q[one].

#[
  #set text(lang: "fr")
  Reuse-fr: #q[deux].
]

Nest-a: #s[a].

Nest-b: #s[#s[b]].

#[
  #set text(lang: "fr")
  == #q[Titre]
]
