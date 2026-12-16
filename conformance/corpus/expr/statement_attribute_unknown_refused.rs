// kind = "error"
// code = "BUSTY002"
// rustc_code = "none"
// notes = "rustc refuses with `cannot find attribute `mystery` in this scope` and no code; this build refuses with BUSTY002 and names the attribute"
//
// A name no rule in this build has classified is refused rather than dropped. The
// accepted set is a table of names, and this case is what keeps it one: accepting an
// unknown attribute would compile a program rustc rejects, and would make every future
// attribute free to slip past the judgement.
// ---
fn main() {
    #[mystery]
    let y = 1;
    println!("{}", y);
}
