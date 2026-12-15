// kind = "error"
// code = "E0665"
//
// The negative beside the row above: an enum that derives `Default` and marks no
// variant has no empty value to answer with, and rustc refuses the derive rather
// than picking the first variant. Before this row's pair, this build refused every
// enum with a `#[default]` too — it read no variant attribute at all — so the
// E0665 sentence named the compiler's own gap. It now names the program's.
// ---
#[derive(Default)]
enum Level {
    Low,
    High,
}

fn main() {
    let _ = Level::default();
}
