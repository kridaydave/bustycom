// kind = "pass"
// stdout = "1\n1 1\n"
// exit = 0
//
// A bare `&&` as one macro argument. `&&a` is `&(&a)` — rustc's reading of the
// joint pair, and `syn`'s — but the fast body parser read `&&` as one token at
// expression start and refused the whole invocation with "the arguments are not
// expressions". `&(&a)`, the spelling that already worked, is on the second line
// beside the binding form so the three answers must agree.
// ---
fn main() {
    let a = 1i32;
    println!("{}", &&a);
    let b = &&a;
    println!("{} {}", b, &(&a));
}
