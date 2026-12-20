// kind = "pass"
// stdout = "unit ok\nsub|--long\n7\nunit over another error\noption unit\ntrue false false true\n"
// exit = 0
//
// `unwrap` on `Result<(), std::fmt::Error>` — clap_builder's
// `write!(sc_names, "|--{l}").unwrap()` (`src/builder/command.rs:4514`). rustc's
// `fmt::Result` is the language's own `Result` at `((), Error)`, and this build
// declares that instantiation as a nominal enum so an `io::Result` can never
// satisfy it; its `impl` carried only the two borrowed tests, so the payload read
// was `E0599` on a program rustc runs.
//
// The neighbours are the narrowing: the same method at a scalar payload and at
// `Result<(), u32>` reads the generic enum's path, `Option<()>::unwrap()` is the
// language's other unit payload, and `is_ok`/`is_err` on both tags are what the
// nominal `impl` already answered. The `Err` direction is
// `fmt/result_unwrap_of_fmt_result_on_err.rs`.
// ---
use std::fmt::Write;

fn main() {
    let ok: Result<(), std::fmt::Error> = Ok(());
    ok.unwrap();
    println!("unit ok");

    let mut names = String::new();
    names.push_str("sub");
    write!(names, "|--{}", "long").unwrap();
    println!("{}", names);

    let scalar: Result<u32, std::fmt::Error> = Ok(7);
    println!("{}", scalar.unwrap());
    let unit_other: Result<(), u32> = Ok(());
    unit_other.unwrap();
    println!("unit over another error");
    let some: Option<()> = Some(());
    some.unwrap();
    println!("option unit");

    let good: Result<(), std::fmt::Error> = Ok(());
    let bad: Result<(), std::fmt::Error> = Err(std::fmt::Error);
    println!("{} {} {} {}", good.is_ok(), good.is_err(), bad.is_ok(), bad.is_err());
}
