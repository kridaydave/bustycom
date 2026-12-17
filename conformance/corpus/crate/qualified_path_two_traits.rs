// kind = "pass"
// stdout = "11\n22\n"
// exit = 0
//
// Two traits providing one associated function to one type, selected by the
// qualified path that names the trait — the reason the spelling exists at all.
// `<Both as Left>::pick()` and `<Both as Right>::pick()` are rustc's two calls,
// and the bare `Both::pick()` between them is its `E0034`.
//
// The path carried this build's ordinary refusal until a qualified path was read
// in call position at all; the shape it must not answer with is `E0034`, which
// claims the program is ambiguous when the program disambiguated it. The two
// answers differ (11 and 22), so a build that picked either trait's impl for both
// lines prints one number twice.
// ---
trait Left {
    fn pick() -> i64;
}

trait Right {
    fn pick() -> i64;
}

struct Both;

impl Left for Both {
    fn pick() -> i64 {
        11
    }
}

impl Right for Both {
    fn pick() -> i64 {
        22
    }
}

fn main() {
    println!("{}", <Both as Left>::pick());
    println!("{}", <Both as Right>::pick());
}
