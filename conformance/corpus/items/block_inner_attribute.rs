// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// An inner attribute at the start of a function body, which is the one place rustc
// takes one unconditionally (`fn f() { #![allow(..)] … }`). `syn`'s block cannot
// carry one, so a compiler that cannot read it refuses a program rustc builds.
fn main() {
    #![allow(unused_variables)]
    let unread = 1;
    println!("{}", unread);
}
