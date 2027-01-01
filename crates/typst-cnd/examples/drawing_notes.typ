#set document(title: "Notes beside drawings", author: "CND")

#let picture = bytes(
  "<svg xmlns='http://www.w3.org/2000/svg' width='200' height='60'>
    <rect x='5' y='15' width='60' height='30' fill='none' stroke='black'/>
    <text x='15' y='34' font-size='12'>Pump</text>
    <line x1='65' y1='30' x2='125' y2='30' stroke='black'/>
    <path d='M125 25 L135 30 L125 35 Z'/>
    <rect x='135' y='15' width='60' height='30' fill='none' stroke='black'/>
    <text x='145' y='34' font-size='12'>Tank</text>
  </svg>",
)

= Notes

#figure(
  {
    image(picture)
    [Source: our own drawing.]
  },
  caption: [Water path],
)
