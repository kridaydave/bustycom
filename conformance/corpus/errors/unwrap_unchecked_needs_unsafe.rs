// kind = "error"
// code = "E0133"
//
// The `unsafe` contract is the caller's: `unwrap_unchecked` reads the payload
// whatever the discriminant says, so rustc refuses a call outside an `unsafe`
// block and this build has to as well. The accepting fix for the payload read
// must not make this one pass.
// ---
fn main() {
    let r: Result<u32, u8> = Ok(7);
    let x = r.unwrap_unchecked();
    println!("{}", x);
}
