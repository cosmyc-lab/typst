// Drawings in SVG images, set straight in the text: each is an image whose
// `alt` says what it shows.
#set document(title: "Drawn images", author: "CND")
#let svg(body, ..named) = image(width: 200pt, ..named, bytes(
  "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 200 100' font-size='10' text-anchor='middle'>" + body + "</svg>",
))

// The label of the link has a ground of its own.
#svg("<path d='M50 50H143' stroke='black'/><path d='M150 50l-8 -4v8z'/>
  <rect x='76' y='43' width='46' height='13' fill='#ccc'/><text x='99' y='53'>accepted</text>
  <g fill='none' stroke='black'><rect x='2' y='38' width='48' height='24'/><rect x='150' y='38' width='48' height='24'/></g>
  <text x='26' y='53'>Draft</text><text x='174' y='53'>Book</text>")

// The strokes stop in the notch of their heads.
#svg("<g stroke='black'><path d='M40 20V90'/><path d='M160 20V90'/><path d='M40 45H156'/><path d='M45 75H160' stroke-dasharray='2 2'/></g>
  <path d='M149 41l10 4l-10 4l4 -4z'/><path d='M51 71l-10 4l10 4l-4 -4z'/>
  <text x='40' y='15'>Ada</text><text x='160' y='15'>Bob</text>
  <text x='100' y='41'>question</text><text x='100' y='71'>answer</text>", alt: "Two people")

#svg("<circle cx='100' cy='50' r='20'/><text x='100' y='90'>Logo</text>", alt: "")

#svg("<circle cx='100' cy='50' r='20'/>")

// Tasks on a scale of days, 2 for each unit.
#svg("<g fill='#48c'><rect x='40' y='10' width='60' height='14'/><rect x='100' y='30' width='20' height='14'/><rect x='60' y='50' width='80' height='14'/></g>
  <text x='70' y='20'>Pour</text><text x='136' y='40'>Dry</text><text x='100' y='60'>Paint</text>
  <text x='18' y='30'>Walls</text><text x='18' y='60'>Rooms</text>
  <g font-size='5'><text x='40' y='90'>2025-01-01</text><text x='100' y='90'>2025-01-31</text><text x='160' y='90'>2025-03-02</text></g>")

// A title within the reach of a slice.
#svg("<path d='M60 60L60 30A30 30 0 1 1 30 60Z' fill='#48c'/><path d='M60 60L30 60A30 30 0 0 1 60 30Z' fill='#c84'/>
  <text x='40' y='20'>Pets</text><rect x='120' y='40' width='8' height='8' fill='#48c'/><rect x='120' y='60' width='8' height='8' fill='#c84'/>
  <text x='146' y='48'>Dogs</text><text x='146' y='68'>Cats</text>")
