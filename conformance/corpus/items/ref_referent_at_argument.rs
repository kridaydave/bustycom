// kind = "pass"
// stdout = "7\n7\n3\n2\nabc \"abc\"\n3\n"
// exit = 0
//
// A borrow of a container keeps the referent it names: `&s` on a `String` is a
// reference to the string and `&v` on a vector is a reference to the vector, so a
// `&T` parameter binds `T` to the pointee — rustc's inference — and the `&str` or
// `&[T]` a parameter may want instead is a coercion the position builds from the
// borrow's place. Before this case the borrow was read as the view itself
// (`&s` was `Ty::Str`, `&v` a slice), which left `fn need<T>(x: &T)` with a
// `&{generic}` nothing could bind and made `&String`/`&Vec<T>` visible nowhere but
// an ascription.
//
// The last lines are the shapes that ride on the same reference: formatting one
// (`println!("{r} {r:?}")` views the `String` rather than taking it), and a loop
// over `&v` walking the vector's slice.
// ---
fn need<T>(x: &T) -> usize {
    7
}

fn take_mut<T>(x: &mut T) {}

fn take_str(x: &str) -> usize {
    x.len()
}

fn take_slice(x: &[u8]) -> usize {
    x.len()
}

fn main() {
    let s = String::from("abc");
    let mut v: Vec<u8> = Vec::new();
    v.push(1);
    v.push(2);
    println!("{}", need(&s));
    println!("{}", need(&v));
    take_mut(&mut v);
    println!("{}", take_str(&s));
    println!("{}", take_slice(&v));
    let r = &s;
    println!("{} {:?}", r, r);
    let mut total = 0u8;
    for x in &v {
        total += *x;
    }
    println!("{}", total);
}
