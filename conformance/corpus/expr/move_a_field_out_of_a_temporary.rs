// kind = "pass"
// stdout = "drop tail\nmoved\ndrop boxed tail\nfrom box\n8\ndrop boxed tail\nend\n"
// exit = 0
//
// A field moved out of a **temporary**. rustc reads a field of a temporary as a
// place of it — E0509 refuses only a type that implements `Drop` — so the field
// leaves, a new binding owns it, and what the temporary still holds is released
// at the end of the statement: `make().inner` moves `inner` out and drops `tail`.
//
// The `Box` line is the same rule through the pointer: `make_box().text` takes
// the field out of the pointee and frees the allocation without running the
// pointee's glue over the field it no longer holds. anyhow writes it at
// `src/error.rs:793` — `Box::new(unsafe { … .boxed() }._object)`.
//
// The `Noisy` fields are the whole point of the expected output: each prints
// once, at its statement's end, and the moved text prints afterwards. A build
// that copied the field instead of moving it would print a `Noisy` twice and
// then free one buffer twice.
// ---
struct Noisy(&'static str);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

struct Inner {
    text: String,
}

struct Outer {
    inner: Inner,
    tail: Noisy,
}

struct Boxed {
    text: String,
    tail: Noisy,
}

fn make() -> Outer {
    Outer { inner: Inner { text: String::from("moved") }, tail: Noisy("tail") }
}

fn make_box() -> Box<Boxed> {
    Box::new(Boxed { text: String::from("from box"), tail: Noisy("boxed tail") })
}

fn consume(text: String) -> usize {
    text.len()
}

fn main() {
    let a = make().inner;
    println!("{}", a.text);
    let b = make_box().text;
    println!("{}", b);
    println!("{}", consume(make_box().text));
    println!("end");
}
