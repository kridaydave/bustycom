// kind = "pass"
// stdout = "both live\ndrop ok\ndrop err\nbound moved\ndrop moved\nend\n"
// exit = 0
//
// A `Result` owns the payload of whichever arm is live and releases exactly that
// one at the end of its scope — the other arm holds nothing to release. A payload a
// `match` binds by value is a move: its body runs at the binding's own end, once,
// and not again when the `Result` it came out of goes away.
//
// Gated by a mutant of `82019a771` that drops only the first variant's payload:
// `drop err` leaves the output and the rest stays, which is the shape of this
// case's failure — the tag is what decides, and a glue that ignores it releases
// one arm's value where the other's was live.
// ---
struct D(&'static str);

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let ok: Result<D, D> = Ok(D("ok"));
    let err: Result<D, D> = Err(D("err"));
    println!("both live");
    core::mem::drop(ok);
    core::mem::drop(err);
    let moved: Result<D, D> = Ok(D("moved"));
    match moved {
        Ok(v) => println!("bound {}", v.0),
        Err(_) => println!("no"),
    }
    println!("end");
}
