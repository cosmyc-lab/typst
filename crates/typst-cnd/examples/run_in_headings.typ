#set document(title: "Run-in headings", author: "CND")
#set heading(numbering: "1.1")
// The third level is printed in the line of the text it titles.
#show heading.where(level: 3): it => {
  text(weight: "bold", counter(heading).display() + [ ] + it.body)
  h(1em)
}
// The fourth one too, below an empty block that parts it from what comes
// before.
#show heading.where(level: 4): it => {
  block(height: 0pt, spacing: 0pt)[]
  text(weight: "bold", it.body)
  h(1em)
}

= Methods

An introduction.

=== Style <style>
Consistent style is *important*.

A second paragraph.

=== Tools

Tools are listed in @style.

==== Colors
Two colors are enough.

=== Empty

= Results
The end.
