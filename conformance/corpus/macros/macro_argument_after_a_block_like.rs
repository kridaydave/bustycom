// kind = "pass"
// stdout = "41 42\n"
// exit = 0
//
// // An operator after a block-like expression inside a macro's argument list.
// // rustc's statement boundary rule makes a statement that *opens* with `unsafe { … }`
// // end at its brace; an argument list is a plain expression list, where no such rule
// // applies and `unsafe { *pointer } + 1` is one expression. Reading the boundary
// // rule at every position split the argument in two and refused the invocation with
// // "the arguments are not expressions", on a program rustc runs.
// ---
fn read_raw(pointer: *const i32) -> i32 {
    unsafe { *pointer }
}

fn main() {
    let n = 41;
    let shared = &n;
    let pointer: *const i32 = shared;
    println!("{} {}", read_raw(pointer), unsafe { *pointer } + 1);
}
