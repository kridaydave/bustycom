// kind = "pass"
// stdout = "literal 7\nborrowed 8\nowned 5\nborrowed-owned 14\nslice 5\nbyte lit 8\nempty vec 0\n"
// exit = 0
// notes = "`fs::write`'s `contents` is rustc's `C: AsRef<[u8]>`: seven text and byte shapes reach it, and each writes its own bytes."
// ---
//
// The acceptance this build spells as one `&[u8]` parameter: rustc's signature is
// `contents: C` with `C: AsRef<[u8]>`, so a literal, a borrowed `&str`, an owned
// `String`, a borrowed `String`, a `&[u8]`, a byte-string literal and a `&Vec<u8>`
// all write their own bytes. Every length below is the byte count of what was
// written, read back with `metadata`.
use std::fs;
use std::fs::metadata;

const BASE: &str = "conformance-fs-write-views";

fn size(name: &str) -> i64 {
    match metadata(name) {
        Ok(found) => found.len() as i64,
        Err(_) => -1,
    }
}

fn main() {
    let _ = fs::remove_dir_all(BASE);
    let _ = fs::create_dir(BASE);

    let borrowed = "borrowed";
    let owned = String::from("owned");
    let borrowed_owned = String::from("borrowed-owned");
    let slice: &[u8] = b"slice";
    let empty: Vec<u8> = Vec::new();

    let _ = fs::write("conformance-fs-write-views/a", "literal");
    let _ = fs::write("conformance-fs-write-views/b", borrowed);
    let _ = fs::write("conformance-fs-write-views/c", owned);
    let _ = fs::write("conformance-fs-write-views/d", &borrowed_owned);
    let _ = fs::write("conformance-fs-write-views/e", slice);
    let _ = fs::write("conformance-fs-write-views/f", b"byte lit");
    let _ = fs::write("conformance-fs-write-views/g", &empty);

    println!("literal {}", size("conformance-fs-write-views/a"));
    println!("borrowed {}", size("conformance-fs-write-views/b"));
    println!("owned {}", size("conformance-fs-write-views/c"));
    println!("borrowed-owned {}", size("conformance-fs-write-views/d"));
    println!("slice {}", size("conformance-fs-write-views/e"));
    println!("byte lit {}", size("conformance-fs-write-views/f"));
    println!("empty vec {}", size("conformance-fs-write-views/g"));

    let _ = fs::remove_dir_all(BASE);
}
