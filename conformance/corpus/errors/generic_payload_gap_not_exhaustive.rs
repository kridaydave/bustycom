// kind = "error"
// code = "E0004"
// ---
//
// The other side of the pair: reading the payload's *instantiated* type must not
// turn a gap into coverage. `Ok(Some(..))` alone leaves `Ok(None)` with no arm,
// and rustc names exactly that. Substituting the arguments must change which type
// the arms are asked about, never how far they reach.
fn main() {
    let r: Result<Option<u8>, u8> = Ok(None);
    match r {
        Ok(Some(v)) => println!("{}", v),
        Err(e) => println!("{}", e),
    }
}
