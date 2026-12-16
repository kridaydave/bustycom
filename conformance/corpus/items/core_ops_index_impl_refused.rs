// kind = "pass"
// stdout = "7\n8\n"
// exit = 0
//
// `impl core::ops::Index for S` and `S(7)[0]`, which is the shape `clap_builder`
// writes at `src/mkeymap.rs:156` and `src/builder/command.rs:5234`: the trait
// promised `type Output`, the method returns `&Self::Output`, and the index
// expression is the call.
//
// This case was a `refuse` (BUSTY002) while `Index` was a name `core::ops`
// shipped as a module and did not build. `x[i]` is now lowered to
// `Index::index(x, i)` through the ordinary method lookup — the operator names
// the trait, so the expression reaches it without an import, exactly as rustc's
// does — and the borrow `&x[i]` is that call's own reference. The name still ends
// in `_refused` because a branch may not remove a case master's scoreboard holds
// and a rename reads as a removal; the header is the current contract.
// ---
struct S(u8);

impl core::ops::Index<usize> for S {
    type Output = u8;
    fn index(&self, at: usize) -> &u8 {
        &self.0
    }
}

fn main() {
    println!("{}", S(7)[0]);
    let s = S(8);
    let r = &s[0];
    println!("{}", *r);
}
