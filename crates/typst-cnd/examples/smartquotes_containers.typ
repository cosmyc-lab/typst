// Smart quotes in the texts of containers: term labels and descriptions, a
// block quote's attribution, a paragraph holding an excluded inline scope,
// a list item, a cell, a caption, an admonition title. A function laid out
// in several of them (here `q`) is read in each, in its own language.
#import "vendor/cnd.typ"
#set document(title: "Smart quotes in containers", author: "typst-cnd")
#set text(lang: "en")

#let q(x) = ["#x"]

/ #q[tone]: Dnone #q[done].
/ #q[ttwo]: Dtwo #text(lang: "fr")[#q[dtwo]].
/ #text(lang: "fr")[#q[tthree]]: Dthree.

#quote(block: true, attribution: [#text(lang: "fr")[#q[Auteur]]])[Qbody: #q[body].]

Artpar: #pdf.artifact[#q[deco]] then #text(lang: "fr")[#q[vrai]].

- Litem: #q[one] and #text(lang: "fr")[#q[deux]].

#table(columns: 1)[Ccell: #text(lang: "fr")["cellule"]]

#figure(rect(width: 1cm, height: 1cm), caption: [Capt: #text(lang: "fr")["légende"]])

#cnd.admonition(kind: "note", title: [Atitle #text(lang: "fr")["titre"]])[Abody.]

#[
  #set text(lang: "ar")
  #set smartquote(quotes: ("«~", "~»"))
  Rtl: مرحبا "سلام" و "عالم"
]

Boxpar: #box[#pdf.artifact[#q[deco]]] then #text(lang: "fr")[#q[vrai]].

#figure(
  placement: top,
  rect(width: 1cm, height: 1cm),
  caption: [Fltop #text(lang: "fr")["haut"]],
)

#figure(
  placement: bottom,
  rect(width: 1cm, height: 1cm),
  caption: [Flbot #text(lang: "fr")["bas"]],
)

#figure(
  placement: top,
  scope: "parent",
  rect(width: 1cm, height: 1cm),
  caption: [Flpar #text(lang: "fr")["parent"]],
)

Fnpar: #box[#pdf.artifact[#footnote[#q[note]]]] then #text(lang: "fr")[#q[vrai]].
