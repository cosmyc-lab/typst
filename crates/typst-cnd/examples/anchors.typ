// Labels on what is no node of its own, and links to them.
#set document(title: "Anchors", author: "A. Author")

// One label on many elements, as templates write to style them.
#show <plain>: set text(gray)
= Told apart <plain>
= By a rule <plain>

// A glossary's key, declared here, whose references lead to the entry.
#show ref.where(target: <key>): link(<entry>)[the key]
#metadata(none) <key>

A word of @key.

See #link(<group>)[a group], #link(<words>)[words],
#link(<words-too>)[more words], #link(<before-list>)[a list],
#link(<end>)[the end], #link(<ornament>)[an ornament] and
#link(<note>)[a note].

Then #link(<last-item>)[the last item], #link(<in-note>)[in a note],
#link(<page-end>)[the end of the page] and #link(<begun>)[a begun line].

#[
  First of the group.

  Second of the group.
] <group>

Some #[named words] <words> in #[a line] <words-too>.#footnote[A note.] <note>

#metadata(none) <unused>

#metadata(none) <before-list>
- An item.

#pdf.artifact[#[Decoration] <ornament>]

#[*Key:* what it means.] <entry>

- One.
- Two.
<last-item>

Noted.#footnote[Note words. #metadata(none) <in-note>]

- #[Begun.

  Gone on.] <begun>

Closing the page. #metadata(none) <page-end>
#pagebreak()

The last words.

#metadata(none) <end>
