// kind = "pass"
// stdout = "3\ndropping 2\ndropping 1\n"
// exit = 0
// ---
// A chain over a `Vec` of a struct that holds a `String` and has a `Drop` of its
// own. On master `393db8d8` this compiled and aborted: the item read out of the
// vector was a copy of the struct's header, the loop's release ran `Drop` and
// then freed the string's buffer, and the vector freed the same buffer at the end
// of `main` (`free(): double free detected in tcache 2`, exit 134). The element
// predicate answered "safe" for any type with a destructor of its own, which is
// the right answer for a value a list releases once and the wrong one for a copy
// that is released too. So the chain was refused by name; now its item is the
// address of the slot, so the loop never owns an element and the drops run once
// each, in rustc's order.
// ---
struct Bag {
    s: String,
}

impl Drop for Bag {
    fn drop(&mut self) {
        println!("dropping {}", self.s.len());
    }
}

fn main() {
    let v: Vec<Bag> = vec![Bag { s: String::from("ab") }, Bag { s: String::from("c") }];
    println!("{}", v.iter().map(|b| b.s.len()).sum::<usize>());
}
