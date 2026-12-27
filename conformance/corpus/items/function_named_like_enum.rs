// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// A function and an enum may share a name, because types and values are two
// namespaces. syn declares `enum Lit` and `pub fn Lit(TokenMarker) -> Lit` for
// `input.peek(Lit)`: the value position must read the function, not answer
// `E0423 expected value, found enum Lit`.
// ---
pub struct Marker;

pub enum Lit {
    A,
}

#[allow(non_snake_case)]
pub fn Lit(_m: Marker) -> Lit {
    Lit::A
}

fn takes<T>(f: T) -> T {
    f
}

fn main() {
    let f: fn(Marker) -> Lit = Lit;
    let value = takes(Lit);
    let _ = (f, value);
    println!("ok");
}
