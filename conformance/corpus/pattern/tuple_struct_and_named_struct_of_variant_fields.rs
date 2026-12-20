// kind = "pass"
// stdout = "tb 4 9\nta 9\nnb 4 9\nna 9\n"
// exit = 0
//
// The same product outside an option: a tuple struct's elements and a named
// struct's fields, one of each written as a variant pattern and the other bound.
// A struct is its one variant's fields, so both are products of two columns.
// ---
enum E { A, B(u8) }
struct S(E, u8);
struct W { e: E, n: u8 }
fn tuple_struct(s: S) -> String {
    match s {
        S(E::A, x) => format!("ta {x}"),
        S(E::B(v), x) => format!("tb {v} {x}"),
    }
}
fn named(w: W) -> String {
    match w {
        W { e: E::A, n: x } => format!("na {x}"),
        W { e: E::B(v), n: x } => format!("nb {v} {x}"),
    }
}
fn main() {
    println!("{}", tuple_struct(S(E::B(4), 9)));
    println!("{}", tuple_struct(S(E::A, 9)));
    println!("{}", named(W { e: E::B(4), n: 9 }));
    println!("{}", named(W { e: E::A, n: 9 }));
}
