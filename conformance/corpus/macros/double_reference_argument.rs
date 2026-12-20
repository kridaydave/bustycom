// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// A bare `&&` as one macro argument. `&&a` is `&(&a)` — rustc's reading of the
// joint pair, and `syn`'s — but the fast body parser read `&&` as one token at
// expression start and refused the whole invocation with "the arguments are not
// expressions". `&(&a)`, the spelling that compiled all along, prints the same
// answer, so the double borrow is the only thing this line claims.
//
// The line is deliberately the whole body: a neighbour such as `let b = &&a;` is a
// bare `&&` outside a macro too, and one is enough to send the body to the slow
// `syn` parser, whose refusal the invocation never sees — a case written that way
// passes on the build that refuses this one.
// ---
fn main() {
    let a = 1i32;
    println!("{}", &&a);
}
