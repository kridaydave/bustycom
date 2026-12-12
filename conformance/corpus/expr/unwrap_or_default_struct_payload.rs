// kind = "refuse"
// stdout = "7\n"
// exit = 0
// code = "BUSTY002"
//
// A refusal rustc does NOT make. `T::default()` here is a body — `Default::default`
// for a struct this program declares — and this build cannot run a user's body
// from a method it lowers as a value, so the default cannot be invented. A shape
// of the right size with the wrong contents would be a silent wrong value, which
// is the one thing a default must never be, so the refusal names the payload type
// instead. rustc prints `7`.
//
// ---
struct Count {
    n: i32,
}

impl Default for Count {
    fn default() -> Count {
        Count { n: 7 }
    }
}

fn main() {
    let o: Option<Count> = None;
    println!("{}", o.unwrap_or_default().n);
}
