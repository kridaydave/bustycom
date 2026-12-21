// kind = "pass"
// stdout = "deep\ndrop deep\n"
// exit = 0
// ---
// The same read with a destructor on the leaf: `v[0].i.d.name` where `D` implements
// `Drop`. rustc borrows the field for the print and drops the element once, at the
// end of `main`, in declaration order — this build refused the read `E0509` ("cannot
// move out of type `D`, which implements the `Drop` trait") because it read the field
// as a move out of a temporary the expression built.
//
// Nothing below the index is a temporary: the element lives in the vector's
// allocation, so the field is read where it lies and the destructor runs once. Both
// lines are the observable difference — a second `drop deep` would be the double
// release, and no `drop deep` at all would be a leaked element.

struct D {
    name: String,
}

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.name);
    }
}

struct In {
    d: D,
}

struct Out {
    i: In,
}

fn main() {
    let v: Vec<Out> = vec![Out { i: In { d: D { name: String::from("deep") } } }];
    println!("{}", v[0].i.d.name);
}
