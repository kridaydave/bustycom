// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// `*w` read as a value through a user `Deref`: the pointee is `Copy`, so rustc
// calls `deref` and copies the target out of the reference it hands back. The
// scalar target here is the shape a `Deref` targeting `i64` takes, where the star is
// a load, not a field read.
// ---
struct Lit(i64);

impl std::ops::Deref for Lit {
    type Target = i64;

    fn deref(&self) -> &i64 {
        &self.0
    }
}

fn main() {
    let l = Lit(9);
    let x: i64 = *l;
    println!("{}", x);
}
