// kind = "pass"
// stdout = ""
// exit = 0
//
// A tuple struct's constructor is a function item under any spelling: `m::T` is
// `fn(i32) -> T` exactly as the bare `T` is. This was a `refuse` row — the
// qualified path refused by name where the bare one did, and the sentence said a
// constructor in a value position is a function pointer this build cannot make.
// The build makes one now, by answering with a closure that captures nothing, so
// the row is promoted in place: the program is rustc's and the answer is rustc's.
// ---
mod m {
    pub struct T(pub i32);
}

fn main() {
    let _g = m::T;
}
