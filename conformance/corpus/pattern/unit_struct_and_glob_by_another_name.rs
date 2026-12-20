// kind = "pass"
// stdout = "31 6 42 8\n"
// exit = 0
//
// The same reading for a unit struct a `use` renamed and for a variant a glob
// imported. Both are values in the value namespace, so a bare name that reaches
// one is a pattern against it — in the whole pattern and in a tuple element
// alike. The unit struct is the shape that catches a wrong enum comparison: it
// carries no variant at all, and `V` over `U` covers everything `U` can be.
// ---
struct U;

use std::option::Option::*;
use U as V;

fn main() {
    let u = U;
    let whole = match u {
        V => 31,
        _ => 0,
    };
    let element = match (u, 6u8) {
        (V, k) => k as i32,
        _ => 0,
    };
    let o: Option<u8> = None;
    let glob_whole = match o {
        None => 42,
        _ => 0,
    };
    let glob_element = match (o, 8u8) {
        (None, k) => k as i32,
        _ => 0,
    };
    println!("{whole} {element} {glob_whole} {glob_element}");
}
