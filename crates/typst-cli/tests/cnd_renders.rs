//! `typst compile --format cnd` with `--cnd-pdf`, `--cnd-preview` and
//! `--cnd-drawings`: a PDF of the whole document, a PNG of its first page and
//! an SVG of each drawing, exported from the layout the CND compile already
//! built.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

/// Environment variables the CLI reads as defaults for its flags. A test
/// must not depend on the environment it runs in (same list as `cnd.rs`).
const CLI_ENV: &[&str] = &[
    "TYPST_CERT",
    "TYPST_ROOT",
    "SOURCE_DATE_EPOCH",
    "TYPST_FEATURES",
    "TYPST_DIAGNOSTIC_FORMAT",
    "TYPST_PACKAGE_PATH",
    "TYPST_PACKAGE_CACHE_PATH",
    "TYPST_FONT_PATHS",
    "TYPST_IGNORE_SYSTEM_FONTS",
    "TYPST_IGNORE_EMBEDDED_FONTS",
];

/// Two pages of 200pt × 100pt.
const TWO_PAGES: &str =
    "#set page(width: 200pt, height: 100pt)\n= One\n#pagebreak()\n= Two\n";

fn exec() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_typst"));
    for var in CLI_ENV {
        cmd.env_remove(var);
    }
    cmd
}

fn write(dir: &Path, rel: &str, data: &str) -> PathBuf {
    let path = dir.join(rel);
    std::fs::write(&path, data).unwrap();
    path
}

fn png_width(bytes: &[u8]) -> u32 {
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "not a PNG");
    // The IHDR chunk follows the signature: length, type, then width (BE).
    u32::from_be_bytes(bytes[16..20].try_into().unwrap())
}

fn pdf_page_count(bytes: Vec<u8>) -> usize {
    let pdf = hayro_syntax::Pdf::new(Arc::new(bytes))
        .unwrap_or_else(|_| panic!("not a readable PDF"));
    pdf.pages().len()
}

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn renders_are_written_from_the_cnd_compile() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.typ", TWO_PAGES);
    let pdf = dir.path().join("document.pdf");
    let png = dir.path().join("page-1.png");
    let out = exec()
        .arg("compile")
        .arg(&main)
        .args(["--format", "cnd", "--cnd-pdf"])
        .arg(&pdf)
        .arg("--cnd-preview")
        .arg(&png)
        .args(["--cnd-preview-ppi", "144"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(dir.path().join("main.cnd").exists());

    let pdf_bytes = std::fs::read(&pdf).unwrap();
    assert!(pdf_bytes.starts_with(b"%PDF-"));
    assert_eq!(pdf_page_count(pdf_bytes), 2);
    // 200pt wide at 144 ppi: 200 × 144 / 72.
    assert_eq!(png_width(&std::fs::read(&png).unwrap()), 400);
}

#[test]
fn the_preview_ppi_defaults_to_72() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.typ", TWO_PAGES);
    let png = dir.path().join("page-1.png");
    let out = exec()
        .arg("compile")
        .arg(&main)
        .args(["--format", "cnd", "--cnd-preview"])
        .arg(&png)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(png_width(&std::fs::read(&png).unwrap()), 200);
    assert!(!dir.path().join("document.pdf").exists());
}

/// The compile of `source` with all renders, and what it warned of. The
/// CND, the PDF and the drawings must be there.
fn compile_all(source: &str) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.typ", source);
    let out = exec()
        .arg("compile")
        .arg(&main)
        .args(["--format", "cnd", "--cnd-pdf"])
        .arg(dir.path().join("main.pdf"))
        .arg("--cnd-preview")
        .arg(dir.path().join("main.png"))
        .arg("--cnd-drawings")
        .arg(dir.path().join("main.json"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{source}: {}", stderr(&out));
    for name in ["main.cnd", "main.pdf", "main.json"] {
        assert!(dir.path().join(name).exists(), "{source}: no {name}");
    }
    let said = stderr(&out);
    (dir, said)
}

/// The renderer allocates every pixel of an image, and traces a glyph from
/// the corner of the page.
#[test]
fn the_preview_leaves_out_what_cannot_be_drawn() {
    let svg = "bytes(\"<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'><rect width='5' height='5'/></svg>\")";
    for item in [
        "#move(dx: 1e30pt)[far]",
        "#place(dx: 1pt * float.inf)[far]",
        "#grid(columns: (1e30pt, 1e30pt))[a][far]",
        &format!("#place(image({svg}, width: 1e6pt))"),
        "#rect(fill: tiling(size: (1e9pt, 1e9pt))[a])",
        "#rect(fill: tiling(size: (0.2pt, 0.2pt))[a])",
    ] {
        let (dir, said) =
            compile_all(&format!("#set page(width: 200pt, height: 100pt)\nHi\n\n{item}"));
        assert!(said.contains("cnd-preview: 1 items cannot be drawn"), "{item}: {said}");
        let png = std::fs::read(dir.path().join("main.png")).unwrap();
        assert_eq!(png_width(&png), 200);
    }
}

#[test]
fn the_preview_of_a_large_page_is_drawn_smaller() {
    let (dir, said) = compile_all("#set page(width: 100000pt, height: 100000pt)\nHi");
    let width = png_width(&std::fs::read(dir.path().join("main.png")).unwrap());
    assert!((3900..=4000).contains(&width), "{width}");
    assert!(!said.contains("warning"), "{said}");

    // A background as large as the page leaves room for an image on it.
    let svg = "bytes(\"<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'><rect width='5' height='5'/></svg>\")";
    let (_dir, said) = compile_all(&format!(
        "#let i = image.with({svg})\n#set page(width: 9000pt, height: 9000pt, background: i(width: 100%))\n#i(width: 5000pt)"
    ));
    assert!(!said.contains("warning"), "{said}");

    let (dir, said) = compile_all("#set page(width: 1e30pt, height: 1e30pt)\nHi");
    assert!(said.contains("cnd-preview: the page is too large"), "{said}");
    assert!(!dir.path().join("main.png").exists());
}

/// A figure drawn by code, a table, a picture made from bytes, and a figure
/// that shows a file.
const DRAWINGS: &str = r##"
#set page(width: 300pt, height: 400pt)
#figure(
  box(width: 100pt, height: 40pt, {
    place(rect(width: 30pt, height: 20pt)[A])
    place(dx: 30pt, dy: 10pt, line(length: 40pt))
    place(dx: 70pt, rect(width: 30pt, height: 20pt)[B])
  }),
  caption: [A long caption that is wider than the drawing over it],
)
#figure(table[1][2], caption: [Numbers])
#let circle = "<svg xmlns='http://www.w3.org/2000/svg' width='50' height='50'><circle cx='25' cy='25' r='20'/></svg>"
#image(bytes(circle), width: 50pt)
#figure(image("file.svg", width: 50pt), caption: [A file])
"##;

fn svg_size(svg: &str) -> (f64, f64) {
    let side = |name: &str| {
        let rest = &svg[svg.find(&format!(" {name}=\"")).unwrap() + name.len() + 3..];
        rest[..rest.find("pt").unwrap()].parse().unwrap()
    };
    (side("width"), side("height"))
}

#[test]
fn a_drawing_is_written_as_a_picture_cut_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.typ", DRAWINGS);
    write(
        dir.path(),
        "file.svg",
        "<svg xmlns='http://www.w3.org/2000/svg' width='50' height='50'><rect width='9' height='9'/></svg>",
    );
    let drawings = dir.path().join("drawings.json");
    let out = exec()
        .arg("compile")
        .arg(&main)
        .args(["--format", "cnd", "--cnd-drawings"])
        .arg(&drawings)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let pictures: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&std::fs::read(&drawings).unwrap()).unwrap();
    let cnd = std::fs::read_to_string(dir.path().join("main.cnd")).unwrap();
    let mut sizes = Vec::new();
    for (id, svg) in &pictures {
        assert!(cnd.contains(id.as_str()), "{id} is no node of the CND");
        let (width, height) = svg_size(svg.as_str().unwrap());
        sizes.push((width.round() as i64, height.round() as i64));
    }
    sizes.sort_unstable();
    // The image made from bytes and the drawing, each with its margin and the
    // drawing's stroke; neither the table nor the file.
    assert_eq!(sizes, [(58, 58), (109, 29)]);
}

#[test]
fn a_decorative_image_at_the_top_is_a_picture_and_no_node() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(
        dir.path(),
        "main.typ",
        r#"
#let square(size) = image(bytes("<svg xmlns='http://www.w3.org/2000/svg' width='50' height='50'><rect width='50' height='50'/></svg>"), width: size)
#set page(width: 400pt, height: 400pt, margin: 40pt, background: square(400pt))
#pdf.artifact(square(24pt))

= Title

#pdf.artifact(square(60pt))
"#,
    );
    let drawings = dir.path().join("drawings.json");
    let out = exec()
        .arg("compile")
        .arg(&main)
        .args(["--format", "cnd", "--cnd-drawings"])
        .arg(&drawings)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let pictures: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&std::fs::read(&drawings).unwrap()).unwrap();
    // Neither the background of the page nor the ornament under the title.
    assert_eq!(pictures.keys().collect::<Vec<_>>(), ["header-1"]);
    let (width, _) = svg_size(pictures["header-1"].as_str().unwrap());
    assert_eq!(width.round() as i64, 32);
    let cnd = std::fs::read_to_string(dir.path().join("main.cnd")).unwrap();
    assert!(!cnd.contains("\"image\""), "{cnd}");
}

#[test]
fn without_the_flags_only_the_cnd_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.typ", TWO_PAGES);
    let out = exec()
        .arg("compile")
        .arg(&main)
        .args(["--format", "cnd"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["main.cnd", "main.typ"]);
}

#[test]
fn an_unwritable_render_is_a_warning_and_keeps_the_cnd() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.typ", TWO_PAGES);
    let missing = dir.path().join("missing");
    let out = exec()
        .arg("compile")
        .arg(&main)
        .args(["--format", "cnd", "--diagnostic-format", "short", "--cnd-pdf"])
        .arg(missing.join("document.pdf"))
        .arg("--cnd-preview")
        .arg(missing.join("page-1.png"))
        .arg("--cnd-drawings")
        .arg(missing.join("drawings.json"))
        .output()
        .unwrap();
    let err = stderr(&out);
    // Printed so a caller parsing these lines can copy them exactly.
    eprintln!("{err}");
    assert!(out.status.success(), "{err}");
    assert!(dir.path().join("main.cnd").exists());
    assert!(
        err.lines()
            .any(|l| l.starts_with("warning: cnd-pdf: failed to write PDF file")),
        "{err}"
    );
    assert!(
        err.lines()
            .any(|l| l.starts_with("warning: cnd-preview: failed to write PNG file")),
        "{err}"
    );
}

#[test]
fn the_render_flags_need_the_cnd_format() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.typ", TWO_PAGES);
    let out = exec()
        .arg("compile")
        .arg(&main)
        .args(["--format", "pdf", "--cnd-pdf"])
        .arg(dir.path().join("x.pdf"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("--cnd-drawings need --format cnd"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn the_preview_ppi_must_be_positive() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.typ", TWO_PAGES);
    let out = exec()
        .arg("compile")
        .arg(&main)
        .args(["--format", "cnd", "--cnd-preview-ppi", "0", "--cnd-preview"])
        .arg(dir.path().join("p.png"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("--cnd-preview-ppi must be a positive number"),
        "{}",
        stderr(&out)
    );
}
