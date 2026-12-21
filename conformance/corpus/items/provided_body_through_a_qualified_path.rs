// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `Show::show(&thing)` where the trait **provides** the body and the impl writes
// nothing: rustc instantiates the declaration's body at `Thing` and prints `7`. This
// build type-checked the call and then failed to link — `undefined reference to
// busty_busty_out_N` — because the qualified dispatcher took the impl header's own
// binds as the instantiation, and an impl that provides nothing has none. The body
// stayed named by the declaration's row, whose body no unit emits.
//
// The instantiation a provided body is called at is `Self` plus the impl's written
// arguments, which is the list the vtable already asks `impl_method_args` for.
// ---
struct Thing;

trait Show {
    fn show(&self) -> u8 {
        7
    }
}

impl Show for Thing {}

fn main() {
    let thing = Thing;
    println!("{}", Show::show(&thing));
}
