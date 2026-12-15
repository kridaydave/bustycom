// kind = "pass"
// stdout = "1 2 3\n3 5 3 5\n9\n"
// exit = 0
//
// A tuple struct's fields bound by position: `Pair(a, b)`, the `..` form that
// leaves a run of them out (`Triple(first, ..)`, and `..` in the middle), and the
// same shape on a tuple variant of an enum. The `..` is a run of however many
// fields are left, so `Triple(..)` binds nothing and still matches.
// ---
struct Pair(u8, u8);

struct Triple(u8, u8, u8);

enum E {
    A(u8, u8, u8),
}

fn main() {
    let p = Pair(1, 2);
    let Pair(a, b) = p;
    println!("{} {} {}", a, b, 3);

    let t = Triple(3, 4, 5);
    let Triple(first, ..) = t;
    let Triple(.., last) = t;
    let Triple(x, .., z) = t;
    println!("{} {} {} {}", first, last, x, z);

    let e = E::A(9, 8, 7);
    match e {
        E::A(f, ..) => println!("{}", f),
    }
}
