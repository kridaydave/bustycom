// kind = "error"
// code = "E0382"
//
// A match that binds an owning payload by value takes it out of the field, and
// rustc refuses a later read of that field: E0382, "borrow of partially moved
// value". The field is emptied, so the program must not be accepted — a build that
// left the field alone would print the payload twice and free one buffer twice.
//
// This is the invariant beside `expr/match_field_place_moves_payload`: the move
// happens for a non-`Copy` payload, and the place it came from is gone.
// ---
struct S {
    v: Option<String>,
}

fn main() {
    let s = S { v: Some(String::from("hi")) };
    let taken = match s.v { Some(x) => x, None => String::from("no") };
    println!("{}", taken);
    println!("{:?}", s.v);
}
