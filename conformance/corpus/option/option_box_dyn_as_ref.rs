// kind = "pass"
// stdout = "true\nfalse\n"
// exit = 0
// ---
//
// `Option::as_ref` on an `Option<Box<dyn Error + Send + Sync>>`: the payload is
// a two-word boxed trait object, and the result is the thin `Option<&Box<dyn>>`
// pointer. clap_builder's `error.inner.source.as_ref()` is this shape.
#[derive(Debug)]
struct E;

impl std::fmt::Display for E {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("e")
    }
}

impl std::error::Error for E {}

fn main() {
    let e: Option<Box<dyn std::error::Error + Send + Sync>> = Some(Box::new(E));
    let r = e.as_ref();
    println!("{}", r.is_some());
    let none: Option<Box<dyn std::error::Error + Send + Sync>> = None;
    println!("{}", none.as_ref().is_some());
}
