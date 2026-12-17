// kind = "pass"
// stdout = "2 3 2\n"
// exit = 0
//
// `self.items.clone()` inside `impl Clone for Holder { fn clone(&self) }` with an
// element that owns a buffer. `Vec::clone` over an owning element is the loop that
// clones each one, and it learns whether its source already reads as a borrow by
// asking the receiver's type — which it asked by *reading the receiver as a value*,
// the very move `&self` forbids. That probe came back `E0507`, the walk then took
// the field by value, and the floor's `vec::IntoIter<T>::clone` (`self.inner.clone()`)
// stopped `proc-macro2` here. The place is asked first now.
// ---
#[derive(Clone)]
enum Payload {
    Text(String),
    Empty,
}

struct Holder {
    items: Vec<Payload>,
}

impl Clone for Holder {
    fn clone(&self) -> Holder {
        Holder { items: self.items.clone() }
    }
}

fn main() {
    let first = Holder { items: vec![Payload::Text(String::from("hi")), Payload::Empty] };
    let mut second = first.clone();
    second.items.push(Payload::Text(String::from("ho")));
    let mut words = 0u8;
    for item in second.items.iter() {
        match item {
            Payload::Text(_text) => {
                words += 1;
            }
            Payload::Empty => {}
        }
    }
    println!("{} {} {}", first.items.len(), second.items.len(), words);
}
