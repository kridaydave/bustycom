// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `alloc::string::String` written as a *path*. `String` is a builtin this build
// models with no declaration, so the walk into `alloc::string` found no item of
// that name — in the very module rustc declares it in — and refused a legal
// program with "`alloc::string` ships as a module and `String` is not built in it
// yet". A `use alloc::string::String;` and an applied path
// (`alloc::vec::Vec<u8>`) each had a reader; a bare path in a signature, an impl
// head or a body's annotation had none. serde_json's `impl Sealed for
// alloc::string::String` is the spelling that found this.
//
// All three positions are here because they are three readers: the impl head, the
// `let` annotation (the body's own `ty_of`, a different arm from the signature's)
// and the call that needs no path at all.
// ---
extern crate alloc;

trait Name {
    fn name(&self) -> i64;
}

impl Name for alloc::string::String {
    fn name(&self) -> i64 {
        self.len() as i64
    }
}

fn main() {
    let s: alloc::string::String = String::from("abc");
    println!("{}", s.name());
}
