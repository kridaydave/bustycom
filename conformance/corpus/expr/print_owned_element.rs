// kind = "pass"
// stdout = "vec=\"alpha\" \"beta\"\narray=\"alpha\" \"beta\"\nbag=alpha beta\nlen=2\n"
// exit = 0
// ---
// Printing an element read out of a sequence whose element owns a buffer. rustc
// borrows the element where it lies and prints it; this build copied it into a
// temporary, the statement released that copy, and the sequence released the same
// buffer — the program printed the right text and then aborted with `free():
// double free detected in tcache 2`.
//
// The three shapes are the ones the copy path reached: a vector of `OsString`, an
// array of it, and a struct that owns a `String` with a `Debug` of its own. A
// `Vec<String>` never took that path and was already clean, which is why the
// element's *glue* — not its ownership — is the question this case pins.
use std::ffi::OsString;
use std::fmt;

struct Bag {
    s: String,
}

impl fmt::Debug for Bag {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.s.as_str());
        fmt::Result::Ok(())
    }
}

fn main() {
    let v: Vec<OsString> = vec![OsString::from("alpha"), OsString::from("beta")];
    println!("vec={:?} {:?}", v[0], v[1]);
    let a: [OsString; 2] = [OsString::from("alpha"), OsString::from("beta")];
    println!("array={:?} {:?}", a[0], a[1]);
    let b: Vec<Bag> = vec![Bag { s: String::from("alpha") }, Bag { s: String::from("beta") }];
    println!("bag={:?} {:?}", b[0], b[1]);
    println!("len={}", v.len());
}
