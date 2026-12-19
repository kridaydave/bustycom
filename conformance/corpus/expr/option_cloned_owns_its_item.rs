// kind = "pass"
// stdout = "row [1, 2, 3]\nrow 3\norig row\nnone\n"
// exit = 0
//
// `cloned` over an `Option<&T>` whose `T` owns storage. rustc's
// `impl<'a, T: Clone> Option<&'a T>::cloned` is `self.map(|x| x.clone())`, so the
// item is its own `Clone` run on the pointee — a second buffer for the `String`
// and for the `Vec` — and the original record keeps the first. The adapter used
// to refuse this shape by name while the direct `x.clone()` beside it compiled,
// because the adapter's item type is the *reference* and the body it needs is the
// pointee's.
//
// The `dup` row is the second neighbour: an `Option<&T>` with `T: Clone` as the
// only bound, where the `Clone` is the parameter's declared bound rather than an
// impl row. The last row is the `None` arm, which builds no item at all.
// ---
#[derive(Clone)]
struct Owned {
    name: String,
    bytes: Vec<u8>,
}

struct Holder {
    held: Option<Owned>,
}

impl Holder {
    fn held(&self) -> Option<&Owned> {
        self.held.as_ref()
    }
}

fn dup<T: Clone>(o: Option<&T>) -> Option<T> {
    o.cloned()
}

fn main() {
    let holder = Holder { held: Some(Owned { name: String::from("row"), bytes: vec![1u8, 2, 3] }) };
    let owned: Option<Owned> = holder.held().cloned();
    match &owned {
        Some(item) => println!("{} {:?}", item.name, item.bytes),
        None => println!("none"),
    }
    match dup(holder.held()) {
        Some(item) => println!("{} {}", item.name, item.bytes.len()),
        None => println!("none"),
    }
    match holder.held() {
        Some(item) => println!("orig {}", item.name),
        None => println!("none"),
    }
    let empty = Holder { held: None };
    let nothing: Option<Owned> = empty.held().cloned();
    println!("{}", if nothing.is_none() { "none" } else { "some" });
}
