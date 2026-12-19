// kind = "error"
// code = "BUSTY002"
// rustc_codes = ["E0599"]
//
// `resize`'s growth path clones its value into the slots it adds, so rustc's
// `impl<T: Clone> ... resize` needs the element's `Clone` and refuses one that has
// none: `the method `resize` exists for struct `Vec<NoClone>`, but its trait bounds
// were not satisfied` (E0599). A resize that byte-copied the value instead would
// compile this and hand two owners one buffer, which is why the refusal is pinned
// here rather than left to the slots that happen to be filled at run time.
//
// This build asks the same question — the element's own `Clone`, by checking the
// call rustc's body makes — and refuses by name because the answer is "no Clone
// reachable from here", which is the surface it reports as `BUSTY002` rather than
// rustc's E0599. The codes differ and both compilers refuse: the program is closed
// either way, and the row rides as a recorded divergence until the bound's
// sentence is rustc's.
// ---
struct NoClone(u32);

fn main() {
    let mut v: Vec<NoClone> = Vec::new();
    v.push(NoClone(1));
    v.resize(3, NoClone(2));
    println!("{}", v.len());
}
