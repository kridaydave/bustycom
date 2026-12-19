// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A refusal rustc does not make, and no longer one this build makes: `T::default()`
// is a body — `Default::default` for a struct this program declares — and the
// method's lowering now calls it rather than needing it folded, so the value is
// produced the way rustc produces it. The wall moved from "cannot invent the
// default" to "is the bound there", which is rustc's own `E0277` when it is not
// (`rustc_contract`'s `no_default` case). Promoted from `refuse` when the body call
// landed; rustc prints `7`.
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
