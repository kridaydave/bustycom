// kind = "error"
// code = "E0119"
//
// A blanket `impl<T: Send> Tag for T` reaches every type, because every type is
// `Send` — so the crate's own `impl Tag for Plain` beside it is rustc's E0119.
// This is the case that makes the auto-trait bound load-bearing rather than
// permissive: while `Plain: Send` read false, the overlap went undetected and the
// program compiled, which is a program rustc refuses.
// ---
trait Tag {
    fn tag(&self) -> u32;
}

impl<T: Send> Tag for T {
    fn tag(&self) -> u32 {
        1
    }
}

struct Plain(u16);

impl Tag for Plain {
    fn tag(&self) -> u32 {
        2
    }
}

fn main() {
    println!("{}", Plain(3).tag());
}
