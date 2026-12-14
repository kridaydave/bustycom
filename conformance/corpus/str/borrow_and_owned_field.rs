// kind = "pass"
// stdout = "mode=fast 8 mode\nalpha alpha=v\nbeta beta=v\n"
// exit = 0
// ---
// A struct that borrows one field and owns the other: toml's parsed `Key<'a>`
// beside its owned value, and serde's `&'de str` field next to a `String` one. The
// borrow is a two-word value and the `String` a three-word one, so the layout is the
// case: a method that reads both, a free function whose lifetime ties the returned
// `&str` to the entry, and a `Vec` of them built from borrows of a local and read
// back through a reference.
//
// The field is written `key: *name` and not `key: name`, because a `for` over
// `&names` hands out `&&str` and this build does not deref-coerce it into the
// `&str` field; rustc does, and the two spellings print the same bytes.
struct Entry<'a> {
    key: &'a str,
    value: String,
}

impl<'a> Entry<'a> {
    fn render(&self) -> String {
        let mut out = String::from(self.key);
        out.push('=');
        out.push_str(&self.value);
        out
    }

    fn width(&self) -> usize {
        self.key.len() + self.value.len()
    }
}

fn pick<'a>(e: &'a Entry<'a>) -> &'a str {
    e.key
}

fn main() {
    let key = String::from("mode");
    let e = Entry { key: &key, value: String::from("fast") };
    println!("{} {} {}", e.render(), e.width(), pick(&e));

    let names = ["alpha", "beta"];
    let mut list: Vec<Entry> = Vec::new();
    for name in &names {
        list.push(Entry { key: *name, value: String::from("v") });
    }
    for item in &list {
        println!("{} {}", item.key, item.render());
    }
}
