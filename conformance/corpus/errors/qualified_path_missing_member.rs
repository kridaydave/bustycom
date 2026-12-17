// kind = "error"
// code = "E0576"
//
// `<Maker as Build>::assemble()` where `Build` is in scope and declares no
// `assemble`. rustc's `E0576` is about the *trait* — the sentence names the trait
// and not the type, because the type may well have an `assemble` through another
// trait, and the path asked this one.
//
// The build used to refuse the whole path as unsupported. Reading it in call
// position must not turn the trait's qualifier into a suggestion: without this row
// the dispatch falls through to the type's own name lookup, which reports the item
// as missing from `Maker` — a sentence about a different question, and the wrong
// code for a reader or a build system to classify on.
// ---
trait Build {
    fn make() -> u8;
}

struct Maker;

impl Build for Maker {
    fn make() -> u8 {
        7
    }
}

fn main() {
    let _value = <Maker as Build>::assemble();
}
