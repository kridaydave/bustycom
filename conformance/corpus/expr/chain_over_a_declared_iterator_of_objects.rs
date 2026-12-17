// kind = "pass"
// stdout = "2\ndone\n"
// exit = 0
//
// A chain over a declared iterator whose item is a trait object, stepped with
// `skip`. The whole shape is anyhow's `chain.rs`: a two-variant state — a linked
// head, and a buffer of `vec::IntoIter<&dyn Trait>` — and `Error::chain().skip(1)`
// over it (`src/fmt.rs:12`).
//
// The buffered variant is what makes this a second rule: the materialised chain's
// iterator is `vec::IntoIter<&dyn Say + 'static>`, and asking that instantiation
// for its `Item` used to refuse — `the associated type `Item` of a type the
// instantiation does not settle` — because a trait-object argument read as an open
// type. A trait object carries no parameter, so the instantiation is settled and
// the item is `&dyn Say`.
//
// `skip(1)` over the two-element buffer is what prints `2`; the linked head holds
// one item, so its `skip(1)` prints nothing and the next line is the program's own.
// ---
extern crate alloc;
use alloc::vec;

trait Say {
    fn say(&self) -> i64;
}
struct One;
impl Say for One {
    fn say(&self) -> i64 { 1 }
}
struct Two;
impl Say for Two {
    fn say(&self) -> i64 { 2 }
}

enum State<'a> {
    Linked { next: Option<&'a (dyn Say + 'static)> },
    Buffered { rest: vec::IntoIter<&'a (dyn Say + 'static)> },
}

struct Chain<'a> {
    state: State<'a>,
}
impl<'a> Chain<'a> {
    fn new(head: &'a (dyn Say + 'static)) -> Self {
        Chain { state: State::Linked { next: Some(head) } }
    }
    fn of(items: Vec<&'a (dyn Say + 'static)>) -> Self {
        Chain { state: State::Buffered { rest: items.into_iter() } }
    }
}
impl<'a> Iterator for Chain<'a> {
    type Item = &'a (dyn Say + 'static);
    fn next(&mut self) -> Option<Self::Item> {
        match &mut self.state {
            State::Linked { next } => {
                let item = (*next)?;
                *next = None;
                Some(item)
            }
            State::Buffered { rest } => rest.next(),
        }
    }
}

fn main() {
    let one = One;
    let two = Two;
    let mut items: Vec<&dyn Say> = Vec::new();
    items.push(&one);
    items.push(&two);
    for item in Chain::of(items).skip(1) {
        println!("{}", item.say());
    }
    let head = One;
    for item in Chain::new(&head).skip(1) {
        println!("only {}", item.say());
    }
    println!("done");
}
