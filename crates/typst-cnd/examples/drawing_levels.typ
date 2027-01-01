#set document(title: "Levels", author: "Jane Doe")
#import "@local/modiagram:0.0.1": ao, connect, en-pathway, modiagram

#figure(caption: [Orbitals], modiagram(
  ao("1sL", 0, ("up",), label: "1s"),
  ao("1sR", 0, ("up",), label: "1s"),
  ao("bond", -0.5, ("pair",), label: $sigma$),
  ao("anti", 0.5, (), label: $sigma^*$),
  connect("1sL", "bond"),
  connect("1sR", "bond"),
))

#figure(caption: [Pathway], modiagram(en-pathway(0, 1.2, -0.4, labels: ("A", "TS", "B"))))
