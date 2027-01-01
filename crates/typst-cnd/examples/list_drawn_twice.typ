// The note moves the end of the list to the next page, where the list is drawn
// again from its first item: each item is said once.
#set document(title: "List drawn twice", author: "typst-cnd")
#set page(width: 12cm, height: 5cm, margin: 1cm)

#stack(dir: ltr, [], enum(
  [Open the box],
  [Read the sheet],
  [Check the parts

    against the sheet],
  [Close the box#footnote[Keep the key.] again

    and store it],
))
