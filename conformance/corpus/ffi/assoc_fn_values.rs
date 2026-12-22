// kind = "pass"
// stdout = "2 3 2 0 2 2\n"
// exit = 0
// ---
// Every shape the seven value rows of clap_builder's `MapValueParser` need, in one
// program: an associated function in `map` position, an owning one pinned by a
// `fn` pointer, a builtin constructor, and a method of a builtin type whose
// address only the position's signature can name. rustc's bytes are the six
// numbers.
use std::ffi::OsString;

fn main() {
    let words = vec![OsString::from("ab"), OsString::from("cde")];
    let lens: Vec<usize> = words.iter().map(OsString::as_os_str).map(|s| s.len()).collect();
    let names = vec![String::from("x"), String::from("yz")];
    let n = names.iter().map(String::as_str).count();
    let mk: fn() -> String = String::new;
    let f: fn(&Vec<i32>) -> &[i32] = Vec::as_slice;
    let v: Vec<i32> = vec![7, 8];
    println!("{} {} {} {} {} {}", lens[0], lens[1], n, mk().len(), f(&v).len(), words.len());
}
