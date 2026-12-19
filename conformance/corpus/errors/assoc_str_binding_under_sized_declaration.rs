// kind = "error"
// code = "E0277"
//
// The other direction of `items/index_output_str_binding`: an associated type
// keeps the `Sized` promise unless its declaration writes `?Sized`, so a `str`
// binding under `trait T { type A; }` is the size refusal it always was. The
// relaxation is read from the declaration rather than granted to every binding,
// which is what keeps this sentence reachable rather than deleted.
// ---
trait T {
    type A;
}

struct S;

impl T for S {
    type A = str;
}

fn main() {
    let s = S;
    println!("{}", 1);
}
