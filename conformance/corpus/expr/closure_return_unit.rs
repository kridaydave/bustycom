// kind = "pass"
// stdout = "no\n"
// exit = 0
//
// A closure that declares no return type holds an open slot, and a bare `return;`
// is what settles it on `()`: rustc runs `|| { return; }`. Asking the slot to equal
// `()` before anything has written it was E0069 for a program that is fine.
// ---
fn main() {
    let f = |x: bool| {
        if x {
            return;
        }
        println!("no");
    };
    f(false);
    let g = || {
        return;
    };
    g();
}
