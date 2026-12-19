// kind = "pass"
// stdout = "held 1\nblock 2\ndrop 4 2\npair 5\ndrop 7 3\ndrop 1 1\n"
// exit = 0
//
// A `Drop` impl with a type parameter of its own, which rustc accepts and this
// build refused by name (`a generic `Drop` impl`): the destructor's body is one
// body per type, so it is substituted at the instantiation the value has. The
// three shapes a caller writes are here together — a local dropped at the end of
// `main`, one dropped early by a block, and a value whose type is reached only
// through another generic type (`Pair<T>` holding `Wrap<T>`), so the nested
// release has to find the same destructor one level down.
//
// The bound is on the type parameter and is what the body calls: `self.value`
// is resolved through `T: Tag`, and the two implementors give different answers
// so a body that ran the wrong instantiation prints a different number rather
// than the same one twice. The fields are released after the body, which is
// rustc's order — `Wrap<T>` holds no field that prints, so that half of the rule
// is `expr/prelude_drop_releases_in_place.rs`'s to pin.
// ---
trait Tag {
    fn tag(&self) -> i64;
}

struct One;

impl Tag for One {
    fn tag(&self) -> i64 {
        1
    }
}

struct Nine(u8);

impl Tag for Nine {
    fn tag(&self) -> i64 {
        self.0 as i64
    }
}

struct Wrap<T: Tag> {
    value: T,
    n: u32,
}

impl<T: Tag> Drop for Wrap<T> {
    fn drop(&mut self) {
        println!("drop {} {}", self.value.tag(), self.n);
    }
}

struct Pair<T: Tag> {
    inner: Wrap<T>,
    tag: u8,
}

fn main() {
    let held = Wrap { value: One, n: 1 };
    println!("held {}", held.n);
    {
        let block = Wrap { value: Nine(4), n: 2 };
        println!("block {}", block.n);
    }
    let pair = Pair { inner: Wrap { value: Nine(7), n: 3 }, tag: 5 };
    println!("pair {}", pair.tag);
}
