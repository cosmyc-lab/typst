#set document(title: "A heading at a page's end", author: "CND")
#set page(width: 12cm, height: 8cm, margin: 1.5cm, header: [Running header], numbering: "1")
// The space the heading ends with falls on the next page: the page number, the
// header and the rest of the first cell come before its end.
#show heading: it => {
  it.body
  v(6pt)
  block(height: 1cm)
}
#table(columns: 2,
  [#lorem(60)], [#v(3.8cm) #heading[Split title] After it.])
