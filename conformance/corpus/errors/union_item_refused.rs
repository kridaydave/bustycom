// kind = "refuse"
// code = "BUSTY002"
// stdout = ""
// exit = 0
//
// A `union` is an item kind this build does not implement, and the refusal is the
// sentence the program gets — even though the union here is *named* by another
// item. That name is what used to win: registration failed on `read`'s parameter
// with `E0425 cannot find type `Bits`` and the compile stopped there, so the
// refusal was never printed and the diagnostic described a consequence rather than
// the cause. The item kinds are decided on the tree, before registration.
// ---
union Bits {
    whole: u64,
}

fn read(b: &Bits) -> u64 {
    unsafe { b.whole }
}

fn main() {
    let bits = Bits { whole: 7 };
    let _ = read(&bits);
}
