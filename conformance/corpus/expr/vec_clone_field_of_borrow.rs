// kind = "pass"
// stdout = "2 2 2\n"
// exit = 0
// ---
// `self.items.clone()` inside `impl Clone for Holder` — a `Vec<String>` read
// through `&self`, cloned into a buffer of its own. rustc's `Clone for Vec<T>` is
// a fresh vector and one clone per element, so this build writes it as that loop
// over `&self.items`.
//
// The walk's receiver is asked for its type through the *place*, not through a
// value read: a read of an owning field of a borrow is a move (`E0507`), which
// nothing here takes — the walk borrows. Asking the value path left the type
// unknown, the copy fell back to walking the field by value, and the caller saw
// the move-out refusal on a program rustc runs.
struct Holder {
    items: Vec<String>,
}

impl Clone for Holder {
    fn clone(&self) -> Holder {
        Holder { items: self.items.clone() }
    }
}

fn main() {
    let holder = Holder { items: vec!["ab".to_string()] };
    let copy = holder.clone();
    println!("{} {} {}", holder.items.len() + copy.items.len(), copy.items[0].len(), holder.items[0].len());
}
