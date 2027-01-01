// What a `context` or `layout` block returns inside an inline box: text
// takes the box's place in the line; a list, a table or a callout is a node.
#set document(title: "Boxed context", author: "CND")

#let value() = context [BC2 from a helper]
#let callout(body) = {
  [#metadata((kind: "note", title: none)) <cnd-admonition>]
  block(body)
  [#metadata(none) <cnd-admonition-end>]
}

BC1 before #box(context [in the line]) after.

Then #box(value()) here.

#box(layout(size => [BC3 laid out.]))

#box(context [BC4 one. #parbreak() BC5 two.])

#box(width: 45%, context callout[BC6 in a callout.])

#box(context [- BC7 item
- BC8 item])

#table(columns: 2, box(context [BC9 cell]), [BC10 cell])

- #box(context [BC11 item])
