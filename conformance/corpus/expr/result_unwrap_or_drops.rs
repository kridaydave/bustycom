// kind = "pass"
// stdout = "drop payload\nafter default\ndrop default\nafter payload\ndrop payload\ndrop default\n"
// exit = 0
//
// `Result::unwrap_or` releases the value it does not answer with, and the order
// is rustc's: on `Err` the payload is dropped inside the call and the default is
// the caller's value afterwards; on `Ok` the default is dropped inside the call
// — it was built eagerly, at the call — and the payload is the caller's.
// ---
struct D(&'static str);

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let bad: Result<D, D> = Err(D("payload"));
    let v = bad.unwrap_or(D("default"));
    println!("after {}", v.0);

    let good: Result<D, D> = Ok(D("payload"));
    let w = good.unwrap_or(D("default"));
    println!("after {}", w.0);
}
