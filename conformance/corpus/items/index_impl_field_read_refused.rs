// kind = "refuse"
// code = "BUSTY002"
// stdout = "solo\n"
// exit = 0
//
// A field read *through* an `Index` output: `cmd.map[&key].value`. rustc makes the
// call and projects the field inside what the reference points at; this build's
// place walk names a projection chain, and the call's return is a value rather
// than a place, so the shape is refused by name rather than copied — a copy of
// `Arg` out of the map's buffer would leave two owners of one `String`.
//
// The borrow one line up is the shape that does work (`items/index_impl_user_type`
// binds it first), which is what makes this a boundary and not a hole: the same
// program with `let a = &cmd.map[&key];` in front compiles and prints the same text.
// ---
use std::ops::Index;

#[derive(PartialEq, Eq)]
struct Id(&'static str);

struct Arg {
    id: Id,
    value: String,
}

struct MKeyMap {
    args: Vec<Arg>,
}

impl Index<&'_ Id> for MKeyMap {
    type Output = Arg;

    fn index(&self, key: &Id) -> &Self::Output {
        for arg in &self.args {
            if arg.id == *key {
                return arg;
            }
        }
        &self.args[0]
    }
}

fn main() {
    let map = MKeyMap { args: vec![Arg { id: Id("solo"), value: String::from("solo") }] };
    let key = Id("solo");
    println!("{}", map[&key].value);
}
