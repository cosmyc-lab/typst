#set document(title: "Charts", author: "Jane Doe")
#set page(height: auto)

// Charts, as the adapter of a package that draws them says them: the data,
// then the drawing, which is not read.
#let mark(value) = [#metadata(value)#label("cnd-scope")]
#let chart(said, drawn) = {
  let empty = (text: none, lim: auto, ticks: (), scale: auto)
  let said = (title: none, axes: (), scale: false, ..said)
  said.x = empty + said.at("x", default: (:))
  said.y = empty + said.at("y", default: (:))
  said.series = said.series.map(one => (text: none, color: none, on: none, ..one))
  [#metadata((chart: said))#label("cnd-graph")]
  mark("quiet")
  drawn
  mark("end")
}
#let picture = image(bytes((0, 90, 180, 255)), format: (encoding: "luma8", width: 2, height: 2), width: 2cm)
#let xs = range(0, 101).map(i => i / 10)

#figure(caption: [Strength], chart((
  title: [Two alloys], x: (text: [Heat]), y: (text: $E = 1/2 m v^2$, scale: "log"),
  series: (
    (kind: "plot", text: [A], x: (20, 100), y: (512, 498), yerr: (m: (6, 7), p: (6, 9))),
    (kind: "bar", text: [B], x: (20, 100), y: (43.5, 1 / 3), base: 0, on: (text: [Rain])),
  ),
), [99 #rect[tick]]))

#figure(caption: [Named], chart((
  x: (ticks: ((0, [North]), (1, [South]))),
  series: (
    (kind: "bar", x: (0, 1), y: (31, 47), base: (0, 5)),
    (kind: "boxplot", x: 1, y: none, boxes: ((median: 3, q1: 2, q3: 3.5, whisker-low: 1, whisker-high: 4, outliers: (9,)),)),
  ),
), rect[North]))

#figure(caption: [Map], chart((
  x: (ticks: ((1, [Cat]), (2, [Dog]))),
  series: ((kind: "colormesh", x: (1, 2), y: (1, 2), z: ((92, 5), (7, 88))),),
), picture))

#figure(caption: [Wave], chart((
  series: ((kind: "plot", x: xs, y: xs.map(x => 4 * x - x * x / 2)),),
), rect[0]))

// Bars on bars: each is as long as its own value.
#figure(caption: [Stacked], chart((
  series: (
    (kind: "bar", text: [Coal], x: (1, 2), y: (60, 48), base: 0),
    (kind: "bar", text: [Wind], x: (1, 2), y: (75, 73), base: (60, 48)),
  ),
), rect[0]))

// The names of the curves are written past their ends, in place of a legend.
#figure(caption: [Ends], chart((
  series: (
    (kind: "plot", x: (1, 2), y: (300, 2)),
    (kind: "plot", x: (1, 2), y: (40, 20)),
    (kind: "place", given: (2.1, 22, [Tablet])),
    (kind: "place", given: (2.1, 2, [Syrup])),
  ),
), rect[0]))

// Each name is written in the color of its curve.
#figure(caption: [Colors], chart((
  series: (
    (kind: "plot", color: "#7a1f3d", x: (1, 2), y: (4, 5)),
    (kind: "plot", color: "#3d5a6c", x: (1, 2), y: (3, 4)),
    (kind: "place", given: (1.2, 4.6, text(fill: rgb("#7a1f3d"))[Price])),
    (kind: "place", given: (1.7, 3.2, text(fill: rgb("#3d5a6c"))[Cost])),
  ),
), rect[0]))

// A histogram: the bars touch, and their sides are at round numbers.
#figure(caption: [Years], chart((
  series: ((kind: "bar", x: (1762.5, 1787.5, 1812.5), y: (6, 17, 24), base: 0, width: 25),),
), rect[0]))

// A curve goes on between the names of its axis: its points are numbers, and
// the names are said beside them.
#let turns = range(0, 60).map(i => 2 * calc.pi * i / 59)
#figure(caption: [Cosine], chart((
  x: (ticks: ((0, $0$), (calc.pi, $pi$), (2 * calc.pi, $2 pi$))),
  series: ((kind: "plot", x: turns, y: turns.map(x => 230 * calc.cos(x))),),
), rect[0]))

#figure(caption: [Decade], chart((
  x: (ticks: ((0, [2000]), (2, [2010]), (4, [2020]))),
  series: ((kind: "plot", x: (0, 1, 2, 3, 4), y: (3, 5, 4, 7, 6)),),
), rect[0]))

#let day(day) = datetime(year: 2026, month: 1, day: day)
#figure(caption: [Days], chart((
  x: (scale: "datetime"),
  series: ((kind: "plot", x: (day(2), day(3)), y: (3, 5)),),
), rect[0]))
