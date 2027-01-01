//! Adapters: what a drawing package knows of its drawing, said beside it.
//!
//! A package that draws a diagram holds its nodes and its links as data
//! before it turns them into strokes. An adapter is a Typst function that
//! stands around one function of a package: it receives the function, the
//! defaults of its parameters, the names it uses of its package and the
//! arguments of the call, calls it, and adds a `metadata` element labelled `<cnd-graph>` that says what the
//! drawing holds. The package itself is not touched, and a document needs
//! no change.
//!
//! An adapter only runs when the document is compiled to a CND
//! ([`Feature::CndAdapters`]). When it fails, because the package changed,
//! the call is made as if there was none. What it hands to the package may
//! also fail later, in the layout: `typst_cnd::compile` then compiles the
//! document again without adapters.

use comemo::TrackedMut;
use typst_library::Feature;
use typst_library::diag::{At, SourceResult};
use typst_library::foundations::{
    Args, BindingGuard, Dict, Func, IntoValue, ParamInfo, Scope, Value, WorldBindingExt,
};
use typst_library::routines::SpanMode;
use typst_syntax::package::PackageSpec;
use typst_syntax::{Span, SyntaxMode, VirtualRoot};

use crate::Vm;

/// The adapters of one package.
struct Package {
    name: &'static str,
    source: &'static str,
    /// Each adapter with the functions it stands around.
    adapters: &'static [(&'static str, &'static [&'static str])],
}

macro_rules! packages {
    ($($name:literal in $file:literal: $adapters:expr;)*) => {
        &[$(Package {
            name: $name,
            source: include_str!(concat!("../adapters/", $file, ".typ")),
            adapters: &$adapters,
        }),*]
    };
}

const PACKAGES: &[Package] = packages! {
    "alchemist" in "alchemist": [("skeletize", &["skeletize"])];
    "circuiteria" in "circuiteria": [
        ("circuit", &["circuit"]),
        ("wire", &["wire"]),
        ("stub", &["stub"]),
        ("group", &["group"]),
        ("element", &[
            "block", "alu", "extender", "multiplexer", "gate-and", "iec-gate-and",
            "gate-nand", "iec-gate-nand", "gate-or", "iec-gate-or", "gate-nor",
            "iec-gate-nor", "gate-xor", "iec-gate-xor", "gate-xnor", "iec-gate-xnor",
            "gate-buf", "iec-gate-buf", "gate-not", "iec-gate-not",
        ]),
    ];
    "commute" in "commute": [("commutative-diagram", &["commutative-diagram"])];
    "diagraph" in "diagraph": [("graph", &["render"])];
    "finite" in "finite": [("automaton", &["automaton"])];
    "fletcher" in "fletcher": [("diagram", &["diagram"])];
    "flowchastic" in "flowchastic": [("flowchart", &["flowchart"])];
    "lilaq" in "lilaq": [
        ("diagram", &["draw-diagram"]),
        ("placed", &["place"]),
        ("series", &[
            "plot", "scatter", "bar", "hbar", "stem", "hstem", "fill-between", "boxplot",
            "hboxplot", "violin", "hviolin", "colormesh", "contour", "quiver", "hlines",
            "vlines", "rect", "ellipse", "line", "path",
        ]),
    ];
    "merman" in "merman": [("mermaid", &["mermaid"])];
    "mmdr" in "mmdr": [("mermaid", &["mermaid"])];
    // Drawn as `zap` does, which it comes from; many symbols borrow the
    // style of another one, so what they are is only said by their function.
    "ohmage" in "zap": [
        ("circuit", &["circuit"]),
        ("symbol", &["symbol"]),
        ("wire", &["wire"]),
        ("kind", &[
            "antenna", "transformer", "circulator", "capacitor", "pcapacitor",
            "ccdiode", "diac", "diode", "led", "photodiode", "schottky", "scr", "triac",
            "tunnel", "tvs", "varactor", "zener", "breaker", "reed", "rotary", "switch",
            "afuse", "fuse", "wfuse", "sparkgap", "surgearrester", "earth", "frame",
            "ground", "nground", "pground", "rground", "tlground", "vcc", "vee",
            "inductor", "bulb", "lamp", "neonlamp", "fibre", "mzm", "diode-tube",
            "dynode", "magnetron", "nixie", "pentode", "tetrode", "triode", "vtube",
            "damper", "inerter", "mass", "spring", "viscoelastic", "crystal", "piezo",
            "ischmitt", "ltristate", "land", "lbuf", "lnand", "lnor", "lnot", "lor",
            "lxnor", "lxor", "schmitt", "heater", "ldr", "potentiometer", "resistor",
            "rheostat", "thermistor", "varistor", "acvsource", "clock", "disource",
            "dvsource", "isource", "vsource", "battery", "cell", "multicell", "pvcell",
            "acgenerator", "acmotor", "dcgenerator", "dcmotor", "gyrator", "igyrator",
            "bjt", "darlington", "igbt", "npn", "phototransistor", "pnp", "hemt",
            "isfet", "mosfet", "nmos", "nmosd", "pmos", "pmosd", "jfet", "njfet",
            "pjfet", "opamp", "mcu", "adc", "dac", "ammeter", "ohmmeter", "round-meter",
            "voltmeter", "wattmeter", "oscilloscope", "currtap", "qiprobe", "qpprobe",
            "qvprobe", "smeter", "thermocouple", "button", "ncbutton", "ncibutton",
            "nobutton", "noibutton", "dflipflop", "dlatch", "flipflop", "jkflipflop",
            "srlatch", "tflipflop", "alu", "comparator", "counter", "dblock", "decoder",
            "demux", "encoder", "fadder", "hadder", "dip", "mux", "qfp", "register",
            "shiftreg", "ujt", "optocoupler", "hall", "buzzer", "connector", "dpdt",
            "microphone", "relay", "speaker", "spdt", "testpoint", "acac", "acdc",
            "dcac", "dcdc", "power-converter", "adder", "dsp", "fft", "fourport",
            "mixer", "phaseshifter", "piattenuator", "saturation", "sigmoid",
            "sinetable", "tattenuator", "twoport", "biast", "coupler", "detector",
            "dipole", "loop-antenna", "match", "microstrip", "mstub", "rfport",
            "splitter", "swrmeter", "waves", "wilkinson", "allpass", "bandpass",
            "bandstop", "filter", "highpass", "lowpass", "notch", "resonant", "amp",
            "amplifier", "fdopamp", "inamp", "ota", "vga", "oscillator", "vco", "xosc",
            "tgate", "sevenseg", "bnc", "plug", "socket", "cpe", "ecapacitor",
            "generic", "memristor", "norator", "nullator", "open", "sgeneric", "short",
            "tgeneric", "xgeneric",
        ]),
    ];
    "modiagram" in "modiagram": [("levels", &["modiagram"])];
    "oxdraw" in "oxdraw": [("mermaid", &["oxdraw"])];
    "pelermaid" in "pelermaid": [("mermaid", &["mermaid"])];
    "quill" in "quill": [("quantum-circuit", &["quantum-circuit"])];
    "tablex" in "tablex": [("table", &["tablex"]), ("grid", &["gridx"])];
    "typed-physics" in "typed-physics": [("scene", &["scene"])];
    "typed-smiles" in "typed-smiles": [
        ("formula", &["ce"]),
        ("smiles", &["smiles"]),
        ("reaction", &["reaction"]),
        ("cycle", &["cycle"]),
    ];
    "zap" in "zap": [
        ("circuit", &["circuit"]),
        ("symbol", &["symbol", "component"]),
        ("wire", &["wire"]),
        // The same symbol drawn otherwise.
        ("kind", &[
            "led", "photodiode", "schottky", "tunnel", "zener", "npn", "pnp", "nmos",
            "pmos", "nmosd", "pmosd", "njfet", "pjfet", "heater", "potentiometer",
            "rheostat", "acvsource", "disource", "dvsource", "acmotor", "dcmotor",
            "afuse", "pcapacitor", "vcc", "vee", "land", "lnand", "lor", "lnor", "lxor",
            "lxnor", "lnot",
        ]),
    ];
};

/// Call `func` through its adapter. `None` when it has none.
pub fn call(vm: &mut Vm, func: &Func, args: &Args, span: Span) -> Option<Value> {
    // A call made by an adapter goes to the package.
    if span.is_detached() || !vm.engine.library.features.is_enabled(Feature::CndAdapters)
    {
        return None;
    }
    let name = func.name()?;
    let id = func.params_span().id()?;
    let VirtualRoot::Package(package) = id.root() else { return None };
    let known = PACKAGES.iter().find(|known| known.name == package.name.as_str())?;
    let (adapter, _) = known
        .adapters
        .iter()
        .find(|(_, functions)| functions.contains(&name))?;
    run(vm, known.source, adapter, name, package, func, args).ok()
}

fn run(
    vm: &mut Vm,
    source: &str,
    adapter: &str,
    name: &str,
    package: &PackageSpec,
    func: &Func,
    args: &Args,
) -> SourceResult<Value> {
    let adapter = crate::eval_string(
        vm.engine.world,
        vm.engine.library,
        TrackedMut::reborrow_mut(&mut vm.engine.sink),
        vm.engine.introspector.into_raw(),
        vm.context,
        &format!("{{ {} {adapter} }}", source.replace("\n#let ", "\nlet ")),
        SpanMode::Uniform(Span::detached()),
        SyntaxMode::Code,
        Scope::new(),
    )?
    .cast::<Func>()
    .at(Span::detached())?;
    let defaults: Dict = func
        .params()
        .filter_map(|param: ParamInfo| Some((param.name()?.into(), param.default()?)))
        .collect();
    let guard = vm.engine.world.silent_binding_guard();
    let mut scope: Dict = func
        .captured()
        .into_iter()
        .flat_map(Scope::iter)
        .filter_map(|(name, binding)| {
            Some((name.clone().into(), binding.read(guard.silent()).ok()?.clone()))
        })
        .collect();
    // To import what else the package exports.
    scope.insert("function".into(), name.into_value());
    scope.insert("package".into(), package.to_string().into_value());
    let mut args = args.clone();
    args.insert(0, Span::detached(), Value::Dict(scope));
    args.insert(0, Span::detached(), Value::Dict(defaults));
    args.insert(0, Span::detached(), Value::Func(func.clone()));
    adapter.call(&mut vm.engine, vm.context, args, Span::detached())
}
