//! What is read off a drawing: links, groups, values. Most tests ask for it in
//! words; the last ones ask for the nodes.

mod common;

use common::{
    all_nodes, cnd_for_example, cnd_in_words, compile_example, node_types, value,
};
use typst_cnd::CndNode;

/// Each figure's caption with its description, in order.
fn descriptions(example: &str) -> Vec<(String, String)> {
    let cnd = cnd_in_words(example);
    all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Figure(figure) => Some(figure),
            _ => None,
        })
        .map(|figure| {
            // An image stays one; any other drawing keeps its source.
            let image = matches!(figure.children[..], [CndNode::Image(_)]);
            assert!(image || (figure.children.is_empty() && figure.raw.is_some()));
            let text = |t| value(t).unwrap_or_default().to_string();
            (text(&figure.caption), text(&figure.description))
        })
        .collect()
}

fn assert_reads(example: &str, expected: &[(&str, &str)]) {
    let found = descriptions(example);
    let found: Vec<(&str, &str)> =
        found.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(found, expected);
}

#[test]
fn links_are_read_with_their_direction_and_label() {
    assert_reads(
        "drawing_links.typ",
        &[
            (
                "Order decision",
                "Order form → Check stock (sent by web); Check stock → Ship \
                 (available); Check stock → Refund (sold out)",
            ),
            ("Reporting lines", "CEO — Sales; CEO — Research; CEO — Finance"),
            (
                "Sign-in sequence",
                "In order: Browser → Gateway (POST /login); Gateway → Database (find user); \
                 Database → Gateway (user row); Gateway → Browser (200 token)",
            ),
            (
                "Zones",
                "Visitor → Proxy; Proxy → Storage; Private network contains Proxy, \
                 Storage",
            ),
            ("Automaton", "q0 → q1 (a); q1 → q2 (b)"),
            ("Commutative diagram", "A × B → C (f); A × B → D (g)"),
            ("Graph", "f — g; e — g"),
            ("Chances", "• — A (0.3); • — A̅ (0.7)"),
            ("Triangle", "K — L; M — L; M — K"),
            ("Relay", "A → B; A → C; B → C"),
            ("Forces", "Vectors: N⃗ points up, from m; P⃗ points down, from m"),
            (
                "Path",
                "Vectors: u points right; v points up and right (45°), from the tip of u",
            ),
        ],
    );
}

#[test]
fn a_figure_that_ends_its_page_leaves_the_footer_out() {
    assert_reads(
        "drawing_page_end.typ",
        &[
            ("Web", "Hawk → Mouse; Hawk — Beetle"),
            (
                "Two scales",
                "Curve, Rain: 1 ≈ 10; 2 ≈ 30; 3 ≈ 20; 4 ≈ 40. Curve, Snow (second \
                 axis): 1 ≈ 15; 2 ≈ 5; 3 ≈ 10; 4 ≈ 5",
            ),
            ("Entity", "Rider — Horse; number — Rider; name — Rider"),
            ("Key", "Marsk — Vey (serves); Marsk — Orlo (attacks)"),
            ("Zones", "Clinic contains Records, Lab; Lab contains Orders, Tests"),
            (
                "Languages",
                "Circles that overlap: Spanish, German; in Spanish and German: Mona; \
                 in Spanish only: Ines; in German only: Jonas",
            ),
        ],
    );
}

#[test]
fn drawings_of_a_kind_of_their_own_are_read_as_such() {
    assert_reads(
        "drawing_told_apart.typ",
        &[
            (
                "Family",
                "Anders — Berit; Anders, Berit → Karen, Ole. man: Anders, Ole; woman: \
                 Berit, Karen; baker: Berit, Ole",
            ),
            (
                "Time",
                "Along the line: Opening at 1810; First clock at 1822; Fire upstairs at \
                 1834; Closing at 1890",
            ),
            ("Ring", "Shares: Oats = 50 %; Rye = 25 %; Maize = 25 %. 200 t"),
            (
                "Network",
                "Lines: Line 1: Airport — Mill — Centre — Field; Line 2: Abbey — Centre \
                 — Dock; Line 2, planned: Dock — Quay",
            ),
            ("Street", "From left to right: Footway (2.5); Track (2); Lane (4)"),
            (
                "Frame",
                "Inner frame contains id, time, flags; Outer frame contains inner \
                 frame, signature",
            ),
        ],
    );
}

#[test]
fn arrows_between_close_nodes_and_points_inside_a_figure_are_read() {
    assert_reads(
        "drawing_close_nodes.typ",
        &[
            ("Tree", "2 → 4; 3 → 5; 1 → 2; 1 → 3"),
            (
                "Triangle",
                "C — B (a); A — B (c); A — C (b); D — C (w); D — B (v); A — D (u)",
            ),
            ("Pairs", "a — 1; a — 2; b — 3; c — 2"),
        ],
    );
}

#[test]
fn charts_are_read_against_their_axes() {
    assert_reads(
        "drawing_charts.typ",
        &[
            (
                "Sales by quarter",
                "Vertical axis: Revenue (k€). Bars, Paris: Q1 ≈ 120; Q2 ≈ 180; \
                 Q3 ≈ 150; Q4 ≈ 240. Bars, Lyon: Q1 ≈ 90; Q2 ≈ 110; Q3 ≈ 160; \
                 Q4 ≈ 200",
            ),
            (
                "Temperature over a day",
                "Vertical axis: Temperature (°C). Horizontal axis: Hour of the day. \
                 Curve: 0 ≈ 2; 4 ≈ 1; 8 ≈ 6; 12 ≈ 14; 16 ≈ 17; 20 ≈ 9; 24 ≈ 4",
            ),
            ("Use of each feature", "Bars: Search = 62 %; Chat = 45 %; Export = 12 %"),
            ("Costs", "Shares: Rent ≈ 50 %; Wages ≈ 30 %; Energy ≈ 20 %"),
            (
                "Hours of study and mark",
                "Points: 0.5 ≈ 22; 1 ≈ 35; 1.5 ≈ 41; 2 ≈ 58; 3 ≈ 77; 3.5 ≈ 92",
            ),
            (
                "Ages",
                "Vertical axis: People. Horizontal axis: Age. Bars: 0 to 10 ≈ 6; \
                 10 to 20 ≈ 18; 20 to 30 ≈ 11",
            ),
            ("Wave", "Curve: 0 ≈ 0; π/2 ≈ 1; π ≈ 0; 3π/2 ≈ -1; 2π ≈ 0"),
            (
                "Crossed",
                "Vertical axis: y. Horizontal axis: x. Curve, red: -2 ≈ 4; 0 ≈ 0; \
                 2 ≈ 4. Curve, g: -4 ≈ 3; 4 ≈ -1. Points: A ≈ (-3, -2); B ≈ (3, 1)",
            ),
            (
                "Boxes",
                "Box plot: Old: median ≈ 8, quartiles ≈ 6 and 12, whiskers ≈ 2 to 18; \
                 New: median ≈ 11, quartiles ≈ 7 and 13, whiskers ≈ 4 to 16",
            ),
            (
                "Unit",
                "Vertical axis: y. Horizontal axis: x. Curve: -2 ≈ 3; -1 ≈ 0; \
                 0 ≈ -1; 1 ≈ 0; 2 ≈ 3",
            ),
            (
                "Rules",
                "Horizontal line, limit at ≈ 2.5. Vertical line at ≈ 4.5. \
                 Curve: 0 ≈ 1; 1 ≈ 2; 2.5 ≈ 4 (crisis); 4 ≈ 1; 5 ≈ 2",
            ),
        ],
    );
}

#[test]
fn drawings_of_a_known_kind_are_read_as_such() {
    assert_reads(
        "drawing_kinds.typ",
        &[
            (
                "Paying",
                "In order: Shop → Bank (charge); alt; paid; Bank → Shop (receipt); \
                 refused; Bank → Shop (reason); end of alt",
            ),
            ("Plan", "Schedule: Design: Jan to Feb; Build: Feb to Apr; Ship: Apr"),
            ("History", "Along the line: 1990: Web; 2007: Phone; 2022: Chat"),
            ("Skills", "Circles that overlap: Design, Code; in Design and Code: UX"),
            ("Loop", "wait → wait (tick)"),
            ("Wiring", "Sensor → Server (MQTT)"),
            (
                "Day",
                "Timetable: Room A: Opening (8:00 to 10:00); Room B: Workshop (9:00 \
                 to 10:00), Panel (10:00 to 12:00); Room C: Posters 9:00 to 12:00",
            ),
            (
                "Confusion",
                "Grid, columns: Predicted; Cat: Cat = 18, Dog = 3; Dog: Cat = 2, \
                 Dog = 31",
            ),
            ("Steps", "Collect → Clean; Clean → Train"),
            ("Century", "Along the line: Radio at 1905; War: 1920 to 1930; Moon at 1950"),
            ("Year", "Schedule: Study: Q1 to Q2; Build: Q2 to Q3; Launch: Q4"),
            (
                "Wind",
                "Arrows: (0, 0) → (0, 0.42); (0, 1) → (0, 1.42); (1, 0) → (1, 0.42); \
                 (1, 1) → (1, 1.42); (2, 0) → (2, 0.42); (2, 1) → (2, 1.42)",
            ),
            ("Search", "1: low is 1; 2:; 3: while low < high; 4: return low"),
            (
                "Signs",
                "t: 0, 3, 7; slope: + between 0 and 3, 0 at 3, − between 3 and 7; \
                 height: increases from 2 at 0 to 9 at 3, decreases from 9 at 3 to 6 at 7",
            ),
            (
                "Pole",
                "t: 0, 3, 7; slope: + between 0 and 3, − between 3 and 7, not defined \
                 at 3; height: increases from its value at 0 to its value just before 3, \
                 decreases from its value just after 3 to its value at 7, not defined \
                 at 3; bend: convex between 0 and 3, concave between 3 and 7",
            ),
            (
                "Fractions",
                "t: 0, π/2, (π+1)/2, 3/2 π; 1/(2t^2): + between 0 and (π+1)/2, \
                 − between (π+1)/2 and 3/2 π",
            ),
            ("Interval", "On the number line: −2 (included) to 4 (excluded)"),
            (
                "Angles",
                "Around the circle, counterclockwise from the right: 0°, 60°, 120°, \
                 180°, 240°, 300°",
            ),
            (
                "Weeks",
                "Schedule: Read: May (2) to May (3); Write: May (4) to July (1); \
                 Print: July (4)",
            ),
            ("Cells", "Ann → Bob; Bob → Cy"),
            ("Ruled", "Dan → Eve; Eve → Flo"),
            ("Tastes", "Ada — milk; Ben — tea; Cleo — milk. juice"),
            (
                "Service",
                "Web → Backend; Gateway → Store; Backend contains Gateway, Store. Mobile",
            ),
        ],
    );
}

/// Names that a grid has no cell for are no reason not to compile.
#[test]
fn a_grid_with_more_names_than_cells_keeps_them() {
    let cnd = cnd_in_words("drawing_grid.typ");
    let nodes = format!("{:?}", cnd.nodes);
    for name in ["p", "s", "t", "w", "11", "19"] {
        assert!(nodes.contains(&format!("\"{name}\"")), "{name} is lost: {nodes}");
    }
}

/// A package's drawing outside any figure is a figure of its own, and its
/// labels are nowhere else; a callout stays its paragraphs.
#[test]
fn a_drawing_outside_any_figure_is_read_where_it_stands() {
    let cnd = cnd_in_words("drawing_loose.typ");
    let said: Vec<String> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Figure(figure) => {
                assert!(figure.children.is_empty() && figure.numbering.is_none());
                Some(format!("[{}]", value(&figure.description).unwrap_or_default()))
            }
            CndNode::Paragraph(par) => Some(par.text.value.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [
            "[Client → Server]",
            "A sentence with  inside it.",
            "[In → Out]",
            "[First → Second]",
            "[Up — Down]",
            "Note",
            "Read A, then B.",
            "Around",
            "[Left → Right]",
            "Last line of the page.",
            "[Moved → Whole]",
            "[Last → Drawing]",
            "First line of the next page.",
        ]
    );
}

/// A theorem is a figure for Typst and a text for its reader: a drawing in it
/// is a node among its paragraphs. A figure of a named kind that only holds a
/// drawing is one.
#[test]
fn a_drawing_in_a_statement_leaves_it_its_words() {
    let cnd = cnd_in_words("drawing_theorem.typ");
    let said: Vec<String> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Figure(figure) => {
                Some(format!("[{}]", value(&figure.description).unwrap_or_default()))
            }
            CndNode::Paragraph(par) => Some(par.text.value.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [
            "[]",
            "Every sequence of these groups induces a longer one",
            "[Left → Right]",
            "and that one ends as well.",
            "[]",
            "A map  is one of the few that keep their order.",
            "[In → Out]",
            "[Client → Server]",
        ]
    );
}

/// An `alt` that only names the drawing does not hide what it shows.
#[test]
fn an_alt_keeps_the_reading_it_does_not_say() {
    assert_reads(
        "drawing_alt.typ",
        &[
            ("Named only", "Architecture. Client → Server"),
            ("Said in full", "The client asks the server."),
        ],
    );
}

/// Where the shapes stand is said: an order, a frame inside another, a box
/// plot on its axis, boxes that touch, bands between bars.
#[test]
fn the_layout_of_a_drawing_is_said() {
    assert_reads(
        "drawing_layouts.typ",
        &[
            ("Layers", "From top to bottom: Transport; Network; Link"),
            ("Record", "From left to right: Version; Length; Payload"),
            ("Frames", "Region contains Files, Network; Network contains Web, Base"),
            (
                "Delays",
                "Box plot: Old: median ≈ 4, quartiles ≈ 3 and 6, whiskers ≈ 1 to 9; \
                 New: median ≈ 3, quartiles ≈ 2 and 5, whiskers ≈ 1 to 5, outliers ≈ 8",
            ),
            ("Keys", "K — C / F; K — N / S"),
            ("Flows", "Flows: Gas → Heat (≈ 18); Gas → Power (≈ 12). In all, Gas: 30"),
        ],
    );
}

/// The words written under an image are not words of the drawing in it.
#[test]
fn a_note_under_an_image_is_said_once() {
    let cnd = cnd_in_words("drawing_notes.typ");
    let nodes = all_nodes(&cnd.nodes);
    let Some(CndNode::Figure(figure)) =
        nodes.iter().find(|node| matches!(node, CndNode::Figure(_)))
    else {
        panic!("no figure")
    };
    assert_eq!(value(&figure.description), Some("Pump → Tank"));
    assert_eq!(node_types(&figure.children), ["image", "paragraph"]);
}

/// An SVG alone in the text says what it shows, unless its `alt` tells it is
/// there for the looks.
#[test]
fn an_image_in_the_text_says_what_it_draws() {
    let cnd = cnd_in_words("drawing_images.typ");
    let alts: Vec<Option<String>> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Image(image) => Some(image.alt.clone()),
            _ => None,
        })
        .collect();
    let expected = [
        Some("Draft → Book (accepted)"),
        Some("Two people. In order: Ada → Bob (question); Bob → Ada (answer)"),
        Some(""),
        None,
        Some(
            "Schedule: Walls: Pour (2025-01-01 to 2025-01-31); Dry (2025-01-31 to \
             2025-02-10); Rooms: Paint (2025-01-11 to 2025-02-20)",
        ),
        Some("Shares: Dogs ≈ 75 %; Cats ≈ 25 %. Pets"),
    ];
    assert_eq!(alts, expected.map(|alt| alt.map(String::from)));
}

#[test]
fn schemes_are_read_by_their_own_rules() {
    assert_reads(
        "drawing_schemes.typ",
        &[
            (
                "Family",
                "Karl — Rosa; Karl, Rosa → Lina, Otto. Squares: Karl, Otto; \
                 circles: Rosa, Lina; filled in black: Rosa, Otto",
            ),
            ("Orbitals", "Levels: 2p = −2; 2s = −5; 1s = −10 (↑↓)"),
            (
                "Count",
                "count(list) { while items are left { if n > 9, yes { print many }, \
                 no { print few } }; stop }",
            ),
            ("Processor", "On a scale: Task B: 2 to 4, 8 to 9; Task A: 0 to 2, 4 to 7"),
            ("Replicas", "In order: Paris → Tokyo; Tokyo: stored; Tokyo → Paris"),
        ],
    );
}

#[test]
fn more_schemes_are_read_by_their_own_rules() {
    assert_reads(
        "drawing_schemes_more.typ",
        &[
            (
                "Classes",
                "Order → Payment. Order: total: Money, pay(); Payment: amount: Money",
            ),
            (
                "Register",
                "Fields: op (7–5): What to do; address (4–1): Where to read; P (0)",
            ),
            (
                "Signals",
                "Signals over time: req: low from 0 to 2, high from 2 to 4, low from 4 to \
                 6; data: A1 from 1 to 3",
            ),
            ("Process", "Flour → Bake; Bake → Loaf"),
            ("Loop", "target → error; error → Valve; Valve → Sensor; Sensor → error"),
            ("Mind map", "Water — Rain"),
            ("Used twice", "One → Two"),
            ("Cell", "Nucleus contains Nucleolus; Membrane contains Nucleus"),
        ],
    );
}

/// A package's drawing keeps what the author wrote, never the inside of the
/// package.
#[test]
fn a_packages_drawing_keeps_its_call() {
    let cnd = cnd_in_words("drawing_source.typ");
    let sources: Vec<Option<String>> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Figure(figure) => Some(figure.raw.as_ref().map(|r| r.value.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        sources,
        [
            Some("link([Client], [Server])".into()),
            Some("link([First], [Second])".into()),
            Some("[#link[In][Out]]".into()),
            None,
        ]
    );
}

/// A package known by an adapter says its own graph, which its strokes only
/// suggest.
#[test]
fn a_known_package_says_what_it_drew() {
    assert_reads(
        "drawing_declared.typ",
        &[
            ("Heads", "Kinase → Ras; Ras → x′1"),
            ("Bar", "MDM2 ⊣ p53"),
            ("Counts", "User — Order, 1 to 1..n"),
            ("Middle", "Particle → Hole"),
            (
                "Blocks",
                "g1: AND gate; PC (Q) → ROM (A) (address); ROM (RD) — g1 (in0); g1 — Z; \
                 I/O; Fetch contains PC, ROM",
            ),
        ],
    );
}

/// Levels of energy are said by the numbers they were given, with what fills
/// them.
#[test]
fn levels_of_energy_keep_their_numbers() {
    assert_reads(
        "drawing_levels.typ",
        &[
            (
                "Orbitals",
                "σ: energy −0.5, ↑↓; 1s (1sL): energy 0, ↑; 1s (1sR): energy 0, ↑; \
                 σ^∗: energy 0.5, empty; 1s (1sL) — σ; 1s (1sR) — σ",
            ),
            ("Pathway", "energies: A = 0 → TS = 1.2 → B = −0.4"),
        ],
    );
}

/// A graph written in DOT is read from its source, with the labels the
/// document gives beside it. One that is not understood is read as an image.
#[test]
fn a_graph_in_dot_is_read_from_its_source() {
    assert_reads(
        "drawing_dot.typ",
        &[
            (
                "Release",
                "Flow: Build step → Test (ok); Build step → Ship \"it\" (ok); Test ↔ Ship \
                 \"it\"; Ship \"it\" ⊣ Build step; start → Build step; lone; EU; Double outline: \
                 EU; Prod contains Test, Europe; Europe contains EU",
            ),
            (
                "Records",
                "List: head, size; Animal: name: string, age: int, speak(); List (head) → \
                 Animal; Animal → Animal (next)",
            ),
            ("Undirected", "x^2 — Bee (bond), 1 to *; Bee — c, 1 to *"),
            ("Rich", "Bold x → k, v"),
            ("Broken", ""),
        ],
    );
    // Read as one drawing: the labels laid over its image are no paragraphs.
    let cnd = cnd_in_words("drawing_dot.typ");
    let CndNode::Figure(release) = &cnd.nodes[0] else { panic!("a figure") };
    assert!(release.children.is_empty() && release.raw.is_some());
}

/// A word written right under the end of a branch, with no line to it, is what
/// stands there. A text that stands apart is not.
#[test]
fn words_under_a_tree_stand_at_its_ends() {
    assert_reads(
        "drawing_words_below.typ",
        &[("Sentence", "S — NP (cats); S — VP (sleep). a note")],
    );
}

/// The body of a floating figure is drawn away from the figure's tags.
#[test]
fn a_floating_figure_keeps_its_drawing() {
    assert_reads(
        "drawing_floats.typ",
        &[
            ("In the text", "A — B"),
            ("At the top", "C — D"),
            ("At the bottom", "E — F"),
            ("On a later page", "G — H"),
        ],
    );
}

/// A chart is said from the data its package was given: what is drawn, a
/// picture included, is not read again.
#[test]
fn a_known_chart_says_its_data() {
    assert_reads(
        "drawing_declared_chart.typ",
        &[
            (
                "Strength",
                "Two alloys. Vertical axis: E = 1/2 m v^2 (log scale). Horizontal axis: \
                 Heat. Curve, A: 20 = 512 ± 6; 100 = 498 (−7, +9). Bars, B (axis: Rain): \
                 20 = 43.5; 100 ≈ 0.3333",
            ),
            (
                "Named",
                "Bars: North = 31; South from 5 to 47. Box plot: South: median ≈ 3, \
                 quartiles ≈ 2 and 3.5, whiskers ≈ 1 to 4, outliers ≈ 9",
            ),
            (
                "Map",
                "Color map: 2 × 2 values, from 5 at (Dog, 1) to 92 at (Cat, 1); across \
                 Cat, Dog; 1: 92, 5; 2: 7, 88",
            ),
            (
                "Wave",
                "Curve: 101 values, at some places 0 = 0; 2 = 6; 4 = 8; 6 = 6; 8 = 0; \
                 10 = -10",
            ),
            (
                "Stacked",
                "Bars, Coal: 1 = 60; 2 = 48. Bars, Wind: 1 = 15 (from 60 to 75); \
                 2 = 25 (from 48 to 73)",
            ),
            ("Ends", "Curve, Syrup: 1 = 300; 2 = 2. Curve, Tablet: 1 = 40; 2 = 20"),
            ("Colors", "Curve, Price: 1 = 4; 2 = 5. Curve, Cost: 1 = 3; 2 = 4"),
            ("Years", "Bars: 1750–1775 = 6; 1775–1800 = 17; 1800–1825 = 24"),
            ("Cosine", "Curve: 60 values, at some places 0 = 230; π ≈ -229.7; 2 π = 230"),
            ("Decade", "Curve: 2000 = 3; 1 = 5; 2010 = 4; 3 = 7; 2020 = 6"),
            ("Days", "Curve: 2026-01-02 = 3; 2026-01-03 = 5"),
        ],
    );
}

/// Names that read the same are told apart, and what is written later in the
/// text is no part of the drawing.
#[test]
fn a_known_drawing_tells_equal_names_apart() {
    assert_reads("drawing_declared_names.typ", &[("Twice", "A [1] → B; B → A [2]")]);
    let cnd = cnd_in_words("drawing_declared_names.typ");
    let drawings = |node: &&CndNode| matches!(node, CndNode::Figure(_));
    assert_eq!(all_nodes(&cnd.nodes).into_iter().filter(drawings).count(), 1);
}

/// Mermaid is read from its source: the image says less, and one that is not
/// understood is still read as an image.
#[test]
fn mermaid_is_read_from_its_source() {
    let cnd = cnd_in_words("drawing_mermaid.typ");
    let said: Vec<Option<&str>> = cnd
        .nodes
        .iter()
        .map(|node| match node {
            CndNode::Figure(figure) => value(&figure.description),
            CndNode::Image(image) => image.alt.as_deref(),
            _ => panic!("a figure or an image: {:?}", node_types(&cnd.nodes)),
        })
        .collect();
    assert_eq!(
        said,
        [
            Some("CUSTOMER — ORDER (places), 1 to 0..n"),
            Some("Start → Idle; Idle → End (crash)"),
            None,
            Some("Sun → Plant"),
        ]
    );
}

/// An adapter that a new version of its package breaks costs its reading,
/// never the document.
#[test]
fn an_adapter_that_fails_leaves_the_document() {
    let cnd = cnd_in_words("drawing_adapter_fails.typ");
    let [CndNode::Figure(figure)] = cnd.nodes.as_slice() else {
        panic!("one figure: {:?}", node_types(&cnd.nodes));
    };
    assert_eq!(value(&figure.caption), Some("Still there"));
}

/// A drawing whose structure is known is a node of its figure, and the
/// description keeps only what the node does not say.
#[test]
fn a_drawing_is_a_node_of_its_figure() {
    let held = |example: &str| -> Vec<(String, Vec<serde_json::Value>)> {
        let cnd = cnd_for_example(example);
        assert_eq!(cnd.cnd_version, "0.7.0");
        let nodes = all_nodes(&cnd.nodes).into_iter();
        let figures = nodes.filter_map(|node| match node {
            CndNode::Figure(figure) => Some(figure),
            _ => None,
        });
        figures
            .map(|figure| {
                let bodies = figure.children.iter().map(|child| {
                    let mut json = serde_json::to_value(child).expect("json");
                    let node = json.as_object_mut().expect("object");
                    node.remove("id");
                    node.remove("location");
                    json
                });
                (value(&figure.description).unwrap_or_default().into(), bodies.collect())
            })
            .collect()
    };

    let links = held("drawing_links.typ");
    let zones = serde_json::json!({
        "type": "graph", "origin": "measured",
        "vertices": [
            {"key": "n0", "text": {"value": "Visitor"}},
            {"key": "n1", "text": {"value": "Proxy"}, "parent": "g0"},
            {"key": "n2", "text": {"value": "Storage"}, "parent": "g0"},
            {"key": "g0", "text": {"value": "Private network"}},
        ],
        "edges": [{"source": "n0", "target": "n1"}, {"source": "n1", "target": "n2"}],
    });
    assert_eq!(links[3], (String::new(), vec![zones]));
    // A sequence has no node yet: its order and its frames are in the words.
    assert!(links[2].0.starts_with("In order: ") && links[2].1.is_empty());

    let charts = held("drawing_declared_chart.typ");
    // Margins of error and a second axis have no place in the node.
    assert!(charts[0].0.contains("512 ± 6") && charts[0].1.is_empty());
    let wave = &charts[3].1[0];
    assert_eq!(wave["origin"], "declared");
    let points = wave["series"][0]["points"].as_array().expect("points");
    assert_eq!((points.len(), &points[40]), (101, &serde_json::json!([4, 8])));
    // Between the names of its axis, a curve stays one of numbers.
    let (said, held_by) = &charts[8];
    assert_eq!(said, "On the horizontal axis: 3.142 = π; 6.283 = 2 π");
    let points = held_by[0]["series"][0]["points"].as_array().expect("points");
    assert!(points.len() == 60 && points.iter().all(|point| point[0].is_number()));
    // Names that are numbers of their own are kept too.
    assert_eq!(charts[9].0, "On the horizontal axis: 0 = 2000; 2 = 2010; 4 = 2020");
    let days = &charts[10].1[0];
    assert_eq!(days["axes"][0]["scale"], "time");
    assert_eq!(days["series"][0]["points"][0], serde_json::json!(["2026-01-02", 3]));

    let dot = held("drawing_dot.typ");
    let graph = &dot[0].1[0];
    assert_eq!((dot[0].0.as_str(), &graph["origin"]), ("Flow", &"parsed".into()));
    let inhibits = serde_json::json!({"source": "c", "target": "a", "kind": "inhibits"});
    assert_eq!(graph["edges"][3], inhibits);
}

/// A figure that holds tables set in a grid, or a frame in a frame with a
/// sentence in each, is a text: its outlines are no groups of a drawing.
#[test]
fn a_figure_of_tables_or_framed_sentences_is_a_text() {
    let cnd = cnd_in_words("figures_of_blocks.typ");
    let [CndNode::Figure(theorem), CndNode::Figure(callout)] = &cnd.nodes[..] else {
        panic!("two figures: {:?}", node_types(&cnd.nodes));
    };
    assert_eq!(node_types(&theorem.children), ["layout"]);
    assert_eq!(node_types(&callout.children), ["paragraph", "paragraph"]);
}

/// What `cnd.graph` and `cnd.chart` say is the node of the drawing they
/// wrap, wherever it stands and whatever draws it, and is no metadata.
#[test]
fn what_the_author_says_of_a_drawing_is_its_node() {
    fn outline(node: &CndNode) -> String {
        let held =
            |nodes: &[CndNode]| nodes.iter().map(outline).collect::<Vec<_>>().join(", ");
        match node {
            CndNode::Figure(figure) => {
                let name = value(&figure.caption).or(figure.kind.as_deref());
                format!("{} [{}]", name.unwrap_or_default(), held(&figure.children))
            }
            CndNode::Graph(graph) => {
                assert_eq!(graph.body.origin.as_deref(), Some("declared"));
                let edges = graph.body.edges.iter();
                let edges = edges.map(|edge| format!("{}>{}", edge.source, edge.target));
                edges.collect::<Vec<_>>().join(" ")
            }
            CndNode::Layout(layout) => {
                let cells = layout.cells.iter().map(|cell| held(&cell.children));
                cells.collect::<Vec<_>>().join(" | ")
            }
            CndNode::List(list) => {
                let items = list.items.iter().map(|item| held(&item.children));
                items.collect::<Vec<_>>().join(" | ")
            }
            CndNode::Paragraph(paragraph) => paragraph.text.value.clone(),
            other => node_types(std::slice::from_ref(other)).join(""),
        }
    }

    let document = compile_example("drawing_authored.typ");
    assert_eq!(typst_cnd::drawing_pages(&document).len(), 9);

    let cnd = cnd_for_example("drawing_authored.typ");
    let nodes = all_nodes(&cnd.nodes);
    assert!(nodes.iter().all(|node| node.base().state_metadata.is_empty()));
    let CndNode::Heading(section) = &cnd.nodes[0] else { panic!("a heading") };
    let found: Vec<String> = section.children.iter().map(outline).collect();
    assert_eq!(
        found,
        [
            "In a figure [order>paid paid>ship]",
            "Around a figure [chart]",
            "Two in one [Left [a>b] | Right [c>d]]",
            // The author says what an image shows too.
            "An image [image, sun>leaf]",
            "Before the image.",
            "image [image, rain>river]",
            "Before the boxes.",
            "image [host>disk]",
            "After the boxes.",
            "An item., image [x>y] | The next one.",
            "A table [table, chart]",
            "theorem [A theorem says more in its words than the small drawing it \
             holds does., image [p>q], Its last words come after the drawing.]",
            "The last paragraph.",
        ]
    );

    let CndNode::Figure(first) = &section.children[0] else { panic!("a figure") };
    let raw = first.raw.as_ref().expect("the source of the drawing");
    assert!(raw.value.starts_with("stack("), "{}", raw.value);
    let CndNode::Figure(growth) = &section.children[1] else { panic!("a figure") };
    assert_eq!(value(&growth.description), None);
    let CndNode::Chart(chart) = &growth.children[0] else { panic!("a chart") };
    assert_eq!(
        serde_json::to_value(&chart.body).expect("json"),
        serde_json::json!({
            "title": {"value": "Growth"},
            "origin": "declared",
            "axes": [
                {"key": "0", "text": {"value": "Hours"}},
                {
                    "key": "1", "text": {"value": "Bacteria"},
                    "unit": "million", "scale": "linear",
                },
            ],
            "series": [
                {
                    "text": {"value": "With glucose"},
                    "points": [[0, 1], [2, 2.5], [4, null]],
                },
                {"kind": "bar", "points": [["2026-01-02", 3]]},
            ],
        })
    );
    // What is written over the drawing and not said stays in words.
    let CndNode::Figure(loose) = &section.children[7] else { panic!("a figure") };
    assert_eq!(value(&loose.description), Some("Also written: A note"));
}

/// The time to read a drawing or a line does not explode with its parts.
#[test]
fn many_parts_are_read_in_a_moment() {
    let start = std::time::Instant::now();
    let found = descriptions("drawing_many_parts.typ");
    let captions: Vec<&str> = found.iter().map(|(caption, _)| caption.as_str()).collect();
    assert_eq!(captions, ["Heat map", "Chain"]);
    // Seconds without optimizations, and many minutes when each part was
    // compared with all the others for each of the others.
    let took = start.elapsed().as_secs();
    assert!(took < 120, "took {took} seconds");
}
