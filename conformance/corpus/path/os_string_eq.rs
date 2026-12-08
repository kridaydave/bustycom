// kind = "pass"
// stdout = "str=a/b\nempty=false\neq=true\nne=true\nowned-eq=true\nset=true\nunset=false\n"
// exit = 0
//
// `OsString` as an owning value: `from`, `to_str`, `is_empty`, equality against a
// `&str` and against another `OsString`, and `env::var_os` answering rustc's
// `Option<OsString>` for a set and an unset name.
// ---
use std::env;
use std::ffi::OsString;

fn main() {
    let owned = OsString::from("a/b");
    println!("str={}", owned.to_str().unwrap());
    println!("empty={}", owned.is_empty());
    println!("eq={}", owned == "a/b");
    println!("ne={}", owned != "a/c");
    let copy = OsString::from("a/b");
    println!("owned-eq={}", owned == copy);
    println!("set={}", env::var_os("PATH").is_some());
    println!("unset={}", env::var_os("BUSTY_NOT_SET_ANYWHERE").is_some());
}
