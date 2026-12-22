// An associated function in path position passed to `map`: the shape clap_builder
// writes as `values.map(OsString::as_os_str)`. The step's signature is what settles
// nothing here (both are receiver-borrowing), so this is the plain value form.
use std::ffi::OsString;

fn main() {
    let words = vec![OsString::from("ab"), OsString::from("cde")];
    let lens: Vec<usize> = words.iter().map(OsString::as_os_str).map(|s| s.len()).collect();
    let names = vec![String::from("x"), String::from("yz")];
    let n = names.iter().map(String::as_str).count();
    println!("{} {} {}", lens[0], lens[1], n);
}
