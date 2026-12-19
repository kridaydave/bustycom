// kind = "pass"
// stdout = "3 3 1\n"
// exit = 0
//
// The attribute's exemption, which is the mirror the dependent cases cannot show:
// inside the crate that wrote `#[non_exhaustive]`, the declaration's variants and
// fields *are* the whole of the type. So a struct literal, a struct pattern with no
// `..`, a one-arm `match` over a one-variant enum and a `let` binding over its variant
// all build, and rustc answers `E0639`/`E0638`/`E0004`/`E0005` for each of them from
// outside.
//
// Every check this property added is asked of a type that came from a metadata image,
// and this is the case that fails if one of them is asked of a type the crate wrote.
// ---
#[non_exhaustive]
struct Config {
    pub width: i64,
}

#[non_exhaustive]
enum Shape {
    Round,
}

fn main() {
    let c = Config { width: 3 };
    let Config { width } = c;
    let s = Shape::Round;
    let n = match s {
        Shape::Round => 1,
    };
    println!("{} {} {}", c.width, width, n);
}
