// kind = "error"
// code = "E0574"
//
// An enum's own name in a struct literal: rustc's "expected struct, variant or
// union type, found enum `E`" under E0574, the code for a name that exists but
// is not a struct, variant or union. The sentence was already right here; the
// code beside it was E0609, the "no field of that name" code, which says nothing
// about a literal.
// ---
enum E {
    A,
}

fn main() {
    let x = E { };
    println!("{}", x as i32);
}
