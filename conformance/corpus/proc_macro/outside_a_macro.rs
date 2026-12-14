// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// A constructor the bridge answers aborts outside a procedural macro, which is what
// rustc does with the same program: the panic's message is stderr and the exit is
// 101. Answering with a value instead would put a wrong token stream into a program
// that compiled and ran, which is the one thing a stand-in surface must not do.
// ---
extern crate proc_macro;

fn main() {
    println!("before");
    let span = proc_macro::Span::call_site();
    let _ident = proc_macro::Ident::new("x", span);
    println!("after");
}
