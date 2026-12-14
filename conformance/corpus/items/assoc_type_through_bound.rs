// kind = "pass"
// stdout = "21 42\nt 3 4\n"
// exit = 0
// ---
// A trait whose associated type is *used through the bound* rather than only
// declared: `key_of<S: Store>` returns `S::Key` without knowing which it is, and
// `numeric<S: Store<Key = i64>>` pins the binding at the call and multiplies what
// comes out of it. Two impls answer with different types, so the projection has to
// pick per instantiation, and a method the trait provides beside it (`size`) is
// dispatched from the same bound.
//
// The shape is `Iterator::Item` used the way every adapter bound writes it
// (`fn drain<I: Iterator<Item = u8>>`), which is what a crate's generic helper does
// without ever naming the concrete iterator.
trait Store {
    type Key;
    fn key(&self) -> Self::Key;
    fn size(&self) -> usize;
}

struct Row {
    id: i64,
    text: String,
}

impl Store for Row {
    type Key = i64;
    fn key(&self) -> i64 {
        self.id
    }
    fn size(&self) -> usize {
        self.text.len()
    }
}

struct Tag {
    name: &'static str,
}

impl Store for Tag {
    type Key = char;
    fn key(&self) -> char {
        't'
    }
    fn size(&self) -> usize {
        self.name.len()
    }
}

fn key_of<S: Store>(s: &S) -> S::Key {
    s.key()
}

fn numeric<S: Store<Key = i64>>(s: &S) -> i64 {
    s.key() * 2
}

fn main() {
    let r = Row { id: 21, text: String::from("abcd") };
    println!("{} {}", key_of(&r), numeric(&r));

    let t = Tag { name: "tag" };
    println!("{} {} {}", key_of(&t), t.size(), r.size());
}
