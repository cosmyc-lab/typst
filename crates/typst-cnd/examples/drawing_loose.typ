#set document(title: "Drawings", author: "Jane Doe")
#import "@local/pkgdraw:0.1.0": callout, link, sketch

#link[Client][Server]

A sentence with #link[In][Out] inside it.

- #link[First][Second]

#sketch[Up][Down]

#callout[Note][Read A, then B.]

#callout[Around][#link[Left][Right]]

#v(1fr)
#block(height: 25pt)[Last line of the page.]

#link[Moved][Whole]

#v(1fr)
#link[Last][Drawing]
#block(height: 25pt)[First line of the next page.]
