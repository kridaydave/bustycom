// kind = "pass"
// stdout = "some\ngot hi\n7\n"
// exit = 0
//
// A unit struct has no storage, and a `&self` method still has to be handed its
// receiver: `&S` is rustc's dangling pointer at the type's own alignment, and
// nothing is ever read through it. `Option<Self::Item>` whose binding is a
// reference is the shape that found this — the `Option` is the answer and the
// zero-sized struct is only the address the call passes.
// ---
trait Cites {
    type Item;
    fn get(&self) -> Option<Self::Item>;
}

struct Marker;

impl Cites for Marker {
    type Item = &'static str;
    fn get(&self) -> Option<Self::Item> {
        Some("hi")
    }
}

impl Marker {
    fn seven(&self) -> i64 {
        7
    }
}

fn main() {
    let m = Marker;
    let v = m.get();
    if v.is_some() {
        println!("{}", "some");
    } else {
        println!("{}", "none");
    }
    match Marker.get() {
        Some(s) => println!("got {}", s),
        None => println!("none"),
    }
    println!("{}", m.seven());
}
