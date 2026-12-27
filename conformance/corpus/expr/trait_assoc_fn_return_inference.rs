// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// ---
// An associated function of a trait whose declared answer is `Result<Self, E>`
// takes `Self` from the expected type: `D::deserialize(3)` here is `<() as D>`.
trait D {
    fn deserialize(v: i32) -> Result<Self, ()>
    where
        Self: Sized;
}
impl D for () {
    fn deserialize(v: i32) -> Result<(), ()> {
        if v > 0 { Ok(()) } else { Err(()) }
    }
}
fn main() {
    let ok: Result<(), ()> = D::deserialize(3);
    println!("{}", ok.is_ok());
}
