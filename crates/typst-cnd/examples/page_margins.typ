// What a letter, a title page and slides print in the margins of a page:
// said once it is content, repeated it is furniture.
#set document(title: "Offer", author: "CND")
#set page(
  width: 12cm, height: 8cm,
  header: context if here().page() == 2 [
    #grid(columns: (1fr, 1fr), [Vandelay Industries], [Date: 3 March 2026])
  ] else if here().page() > 2 [Vandelay, offer 12 #h(1fr) #here().page()],
  footer: context [Page #here().page() of 5],
)
#page(foreground: align(center + horizon)[A title page set in front], header: none)[]

Dear Ms Chen,

#lorem(260)

= Terms
Thirty days.

#pagebreak()
#set page(header: context {
  let titles = query(selector(heading).before(here()))
  if titles.len() > 0 [Part #titles.last().body]
}, footer: [#pdf.artifact[Do not read this.]])
Paid in euros.

#set page(footer: [Signed by hand])

= Orders
#v(1fr)
- #lorem(60)
  - Kept in its item.
