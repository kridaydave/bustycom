// kind = "pass"
// stdout = "Manual { a: 1, labels: [\"x\", \"y\"] }\nManual {\n    a: 1,\n    labels: [\n        \"x\",\n        \"y\",\n    ],\n}\n"
// exit = 0
//
// The alternate form through `core::fmt`'s builders rather than a derive:
// `f.debug_struct(..).field(..).finish()`. Two things had to hold. The builders
// write a break and one indent level per field — and the `#` flag they read has
// to survive the `write!(f, "{:?}", value)` each field's body makes, which is
// its own format string: here the flag is saved around a nested `write!` and put
// back, which is what rustc gets for free from rebuilding a `Formatter` per
// placeholder. The field's own value is then written with `{:#?}`, so the array
// field breaks inside the struct the way rustc's does.
// ---
struct Manual {
    a: i64,
    labels: [&'static str; 2],
}

impl std::fmt::Debug for Manual {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Manual")
            .field("a", &self.a)
            .field("labels", &self.labels)
            .finish()
    }
}

fn main() {
    let m = Manual { a: 1, labels: ["x", "y"] };
    println!("{:?}", m);
    println!("{:#?}", m);
}
