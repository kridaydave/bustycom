// kind = "pass"
// stdout = "ab!\ntrue\nError\n"
// exit = 0
// ---
// `fmt::Result` is this build's nominal enum, but rustc's is
// `Result<(), fmt::Error>`: a body that spells the generic `Result`'s path in a
// pattern or a constructor — serde_json's `tri!` macro writes
// `core::result::Result::Ok(val)` and `return core::result::Result::Err(err)` on
// a `fmt::Result` — is accepted there and here. `?` on a `fmt::Result` in a
// body returning one still propagates, and `fmt::Error` prints as before.
use std::fmt;

fn write2(f: &mut fmt::Formatter) -> fmt::Result {
    f.write_str("a")?;
    f.write_str("b")?;
    Ok(())
}

struct S;
impl fmt::Debug for S {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match write2(f) {
            core::result::Result::Ok(val) => val,
            core::result::Result::Err(err) => return core::result::Result::Err(err),
        }
        f.write_str("!")
    }
}

fn main() {
    println!("{:?}", S);
    let r: fmt::Result = Ok(());
    println!("{}", r.is_ok());
    let e: fmt::Error = fmt::Error;
    println!("{:?}", e);
}
