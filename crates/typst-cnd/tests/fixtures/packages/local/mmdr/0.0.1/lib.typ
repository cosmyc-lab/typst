/// What the real package does with a diagram: one image, here with the box
/// of its first name only.
#let mermaid(code) = image(
  bytes("<svg xmlns='http://www.w3.org/2000/svg' width='90' height='30'><rect x='2' y='2' width='80' height='24' fill='none' stroke='black'/></svg>"),
  format: "svg",
)
