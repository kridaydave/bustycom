// kind = "error"
// code = "E0308"
// ---
// The coercion looks at the reference it is given and never through it: a
// `&String` where a `*const u8` is wanted, and a `&&u8` where a `*const u8` is,
// are both rustc's `E0308` and both stay refused here. rustc's coercion list has
// `&T` into `*const T` for *one* reference and no autoderef, so a build that
// looked through a second layer would accept programs rustc rejects — and would
// hand out a pointer to a `String`'s header as if it were bytes.
//
// `&s.name` on a `String` field is the shape that would tempt a wider rule: it is
// a borrow of a field, one ordinary reference, whose pointee is not the element.
fn take(p: *const u8) -> u8 {
    unsafe { *p }
}

struct Named {
    name: String,
}

fn main() {
    let s = Named {
        name: String::from("hi"),
    };
    println!("{}", take(&s.name));
}
