// kind = "pass"
// stdout = "6\n7\n"
// exit = 0
//
// The control for `errors/call_value_fnmut_field_mut.rs`: with `mut w` the same
// `FnMut` closure in the same field is callable, and each call writes the value it
// captured — so the `mut` rule refuses one program and not the other.
// ---
struct Wrapper<F: FnMut(i64) -> i64> {
    body: F,
}

fn main() {
    let mut n = 0;
    let mut w = Wrapper { body: |x: i64| {
        n += 1;
        x + n
    } };
    println!("{}", (w.body)(5));
    println!("{}", (w.body)(5));
}
