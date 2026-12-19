// `Option::unwrap_or_default` on a payload whose `Default` is a *body* — clap's
// `self.get_num_args().unwrap_or_default()` over a `ValueRange`
// (`clap_builder/src/builder/arg.rs:4441`). This build folds the `Default` of a
// builtin into a literal; a struct's or an enum's is the crate's own
// `impl Default`, so the default is that body's call — `T::default()`, resolved
// exactly as the source spelling resolves it — and a payload with no impl at all
// is rustc's `E0277`, not a missing name.
#[derive(Default)]
struct Range {
    start: u32,
    end: Option<u32>,
}

enum Mode {
    Fast,
    Slow,
}

impl Default for Mode {
    fn default() -> Self {
        Mode::Slow
    }
}

struct Plain {
    word: String,
}

impl Plain {
    fn default() -> Plain {
        Plain { word: String::from("plain") }
    }
}

impl Default for Plain {
    fn default() -> Self {
        Plain::default()
    }
}

fn main() {
    let none: Option<Range> = None;
    let range = none.unwrap_or_default();
    println!("{} {}", range.start, range.end.is_none());

    let some: Option<Range> = Some(Range { start: 5, end: Some(9) });
    println!("{}", some.unwrap_or_default().start);

    let mode: Option<Mode> = None;
    match mode.unwrap_or_default() {
        Mode::Fast => println!("fast"),
        Mode::Slow => println!("slow"),
    }

    // A default that allocates: the call's answer owns its own buffer.
    let plain: Option<Plain> = None;
    let built = plain.unwrap_or_default();
    println!("{}", built.word.len());
}
