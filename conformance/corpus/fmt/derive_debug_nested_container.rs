// kind = "pass"
// stdout = "MatchedArg { indices: [0, 2], vals: [[AnyValue(one), AnyValue(other)], []], raw_vals: [[\"a\", \"bb\"]] }\nMatchedArg { indices: [], vals: [], raw_vals: [] }\nGrid([[1, 2], []])\nSlots { rows: [Some(\"x\"), None] }\nEmpty\n"
// exit = 0
//
// A `#[derive(Debug)]` over a container whose element is itself a container. The
// walk refused this by name — "this build walks one container at a time" — on the
// reading that a nested element could not be printed. It can: printing only
// borrows what it reads, so the walk that prints a vector's element prints a
// vector's element again as deep as the type nests.
//
// `MatchedArg` is `clap_builder 4.6.10`'s `src/parser/matches/matched_arg.rs:15`,
// the field that stopped the crate at `expand` — a `Vec<Vec<AnyValue>>` whose
// element prints through a manual `impl Debug` rather than a derive, beside the
// `Vec<Vec<OsString>>`-shaped text field. The element's own impl is written here
// with the `std::fmt::Result` spelling this build names, and `AnyValue` clones
// through its derive; the empty vectors are printed as the empty brackets they
// are, not as a skipped field.
//
// The variants are the other positions a field's type is written in: a tuple
// variant's payload, a named variant's field, a unit variant, and a two-deep
// `Vec<Option<String>>` behind the named one.
// ---
#[derive(Clone)]
struct AnyValue {
    n: u8,
}

impl std::fmt::Debug for AnyValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AnyValue(");
        f.write_str(if self.n == 1 { "one" } else { "other" });
        f.write_str(")")
    }
}

#[derive(Debug, Clone)]
struct MatchedArg {
    indices: Vec<usize>,
    vals: Vec<Vec<AnyValue>>,
    raw_vals: Vec<Vec<String>>,
}

#[derive(Debug)]
enum Shape {
    Grid(Vec<Vec<u8>>),
    Slots { rows: Vec<Option<String>> },
    Empty,
}

fn main() {
    let mut vals: Vec<Vec<AnyValue>> = Vec::new();
    vals.push(vec![AnyValue { n: 1 }, AnyValue { n: 2 }]);
    vals.push(Vec::new());
    let mut raw: Vec<Vec<String>> = Vec::new();
    raw.push(vec![String::from("a"), String::from("bb")]);
    let arg = MatchedArg { indices: vec![0usize, 2], vals: vals, raw_vals: raw };
    println!("{:?}", arg);
    let none = MatchedArg { indices: Vec::new(), vals: Vec::new(), raw_vals: Vec::new() };
    println!("{:?}", none);
    println!("{:?}", Shape::Grid(vec![vec![1u8, 2], vec![]]));
    let mut rows: Vec<Option<String>> = Vec::new();
    rows.push(Some(String::from("x")));
    rows.push(None);
    println!("{:?}", Shape::Slots { rows: rows });
    println!("{:?}", Shape::Empty);
}
