// kind = "pass"
// stdout = "7\n2.5\n9\n"
// exit = 0
//
// The payload of `get` and `first` on a borrowed `Vec<T>`: three reads of an
// element through the reference those methods answer, at three widths, each in a
// function whose element is the body's own parameter.
//
// `subst_ty` left the element of a reference to a container open on purpose, to
// keep `v[0]` rustc's `E0507` where the element owns a buffer. That left the
// *instance* body holding a `Ty::Param` nothing downstream resolved, so `*x` over
// `v.get(0).unwrap()` was `E0308 expected u8, found {type parameter}` — and the
// plain `v[0]` beside it was refused by name. Both are programs rustc runs.
//
// The widths are what makes the settle visible rather than incidental: a `u8`,
// a `f64` and a `u16` are 1, 8 and 2 bytes, and the address of an element is its
// index times that width. A build that settled the expression's element while the
// sequence's own type stayed open computed an address of stride zero, which reads
// element 0 for every index and prints a value from bytes that are not its own —
// so the second and third lines are the check that the place settled with the
// payload, and not only the type written on the answer.
// ---
fn at<T: Copy>(v: &Vec<T>) -> T {
    let x = v.get(0).unwrap();
    *x
}

fn second<T: Copy>(v: &Vec<T>) -> T {
    *v.get(1).unwrap()
}

fn head<T: Copy>(v: &Vec<T>) -> T {
    *v.first().unwrap()
}

fn main() {
    let a = vec![7u8];
    let b = vec![1.5f64, 2.5];
    let c = vec![9u16, 4];
    println!("{}", at(&a));
    println!("{}", second(&b));
    println!("{}", head(&c));
}
