// kind = "pass"
// stdout = "2 1 1\n"
// exit = 0
// ---
// An exclusive borrow's read is not a move. rustc reborrows it at a position that
// asks for a `&mut` — `bump(r)` borrows through `r`, so `r` is still there for the
// second call — and this build, which reborrows nothing, reads the two words as a
// copy. Either way the binding stays live, which is what makes reading `v` after
// the calls legal; treating the read as a move refuses a program rustc compiles.
//
// The `Copy` marker is a different question and answers false for these shapes
// (`items/copy_bound_mut_slice_impl.rs`): a copy that ends no borrow is not a
// `Copy` impl.
fn bump(x: &mut u8) {
    *x += 1;
}

fn first(values: &mut [u8]) -> u8 {
    values[0]
}

fn main() {
    let mut v = 0u8;
    let r = &mut v;
    bump(r);
    bump(r);
    let mut data = [1u8, 2, 3];
    let s: &mut [u8] = &mut data;
    let a = first(s);
    let b = first(s);
    println!("{} {} {}", v, a, b);
}
