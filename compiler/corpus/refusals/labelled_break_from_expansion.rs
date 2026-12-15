// A label a `macro_rules!` transcriber writes is the expansion's own name: rustc's
// mixed-site hygiene gives `'outer` here the definition's context, so the `break`
// the call site wrote names nothing and is refused with E0426. Resolution by name
// alone compiled this and ran it.
macro_rules! wrap {
    ($($body:tt)*) => {
        'outer: loop {
            $($body)*
        }
    };
}

fn main() {
    wrap! {
        break 'outer;
    }
}
