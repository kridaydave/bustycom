// `Result<(), std::fmt::Error>::unwrap` — clap_builder's
// `write!(sc_names, "|--{l}").unwrap()` (`src/builder/command.rs:4514`). rustc's
// `fmt::Result` is `Result<(), fmt::Error>`, and this build declares that one
// instantiation as a nominal enum of its own, so its `impl` has to carry the
// payload read as well as the two borrowed tests.
//
// The neighbours are here because the narrowing is what could go wrong: the same
// `unwrap` on a scalar payload and on a `Result<(), SomeOtherError>` reads the
// generic enum's path, and `Option<()>::unwrap` is the other unit payload in the
// language. Each prints its answer rather than merely compiling.

use std::fmt::Write;

fn main() {
    let ok: Result<(), std::fmt::Error> = Ok(());
    ok.unwrap();
    println!("unit ok");

    // The shape the crate writes: two writes into one `String` through
    // `std::fmt::Write`, each answering `fmt::Result` and each read back out.
    let mut names = String::new();
    names.push_str("sub");
    write!(names, "|--{}", "long").unwrap();
    write!(names, "|={}", 7).unwrap();
    println!("{}", names);

    // The generic enum's surface at the other payloads is untouched.
    let scalar: Result<u32, std::fmt::Error> = Ok(7);
    println!("{}", scalar.unwrap());
    let unit_other: Result<(), u32> = Ok(());
    unit_other.unwrap();
    println!("unit over another error");
    let some: Option<()> = Some(());
    some.unwrap();
    println!("option unit");

    // The two borrowed questions this type already answered, on both tags.
    let good: Result<(), std::fmt::Error> = Ok(());
    let bad: Result<(), std::fmt::Error> = Err(std::fmt::Error);
    println!("{} {} {} {}", good.is_ok(), good.is_err(), bad.is_ok(), bad.is_err());

    // And `?` carries the `Err` out of a body declaring the alias, which is the
    // other way a `fmt::Result` value is read; the value the body answers is then
    // read back out by the method under test.
    let reported: Result<(), std::fmt::Error> = report();
    reported.unwrap();
    println!("reported");
}

fn report() -> Result<(), std::fmt::Error> {
    let mut text = String::new();
    write!(&mut text, "{}", 42)?;
    println!("{}", text);
    Ok(())
}
