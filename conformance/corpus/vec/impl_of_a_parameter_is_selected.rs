// kind = "pass"
// stdout = "42 1\n"
// exit = 0
//
// The call selects the container's impl, not the element's method. `Vec<Val>` has an
// `impl Mk for Vec<T>` answering `42` and its element `Val` answers `3`; the receiver
// is a vector, so the vector's block is the one that runs. A lookup that fell through
// to the element — through a deref, or by matching the open template against the
// element rather than the container — would print `3 1` here and pass every check
// that only asks whether the program compiles.
//
// `len` on the same value is the builtin sequence method, which must keep answering
// beside the declared one.
// ---
trait Mk {
    fn mk(&self) -> i64;
}

struct Val(i64);

impl Mk for Val {
    fn mk(&self) -> i64 {
        self.0
    }
}

impl<T: Mk> Mk for Vec<T> {
    fn mk(&self) -> i64 {
        42
    }
}

fn main() {
    let v = vec![Val(3)];
    println!("{} {}", v.mk(), v.len());
}
