// kind = "error"
// code = "E0603"
//
// A public function inside a private module, reached from outside: rustc refuses the
// step through `b`, not the item, and carries `E0603` for it.
// ---
mod a;

fn main() {
    a::b::f();
}
