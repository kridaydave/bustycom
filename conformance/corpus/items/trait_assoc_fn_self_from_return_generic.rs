// kind = "pass"
// stdout = "ok\n"
// exit = 0
// ---
// The expected return type settles a trait associated function's Self even when
// the method declares its own type parameter inferred from the argument.
struct Err;
struct Val;
trait Deser: Sized {
    fn deserialize<D>(d: D) -> Result<Self, D::Error>
    where
        D: Deserializer;
}
trait Deserializer {
    type Error;
}
impl Deserializer for Val {
    type Error = Err;
}
impl Deser for () {
    fn deserialize<D>(_d: D) -> Result<Self, D::Error>
    where
        D: Deserializer,
    {
        Ok(())
    }
}
fn parse(v: Val) -> Result<(), Err> {
    Deser::deserialize(v)
}
fn main() {
    let _ = parse(Val);
    println!("ok");
}
