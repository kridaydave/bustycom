// kind = "pass"
// stdout = "name=Some(\"item.tar.gz\")\nstem=Some(\"item.tar\")\next=Some(\"gz\")\n"
// exit = 0
// notes = "`Path::new` over a literal, read through `file_name`, `file_stem` and `extension`."
// ---
//
// The three component readers are rustc's *borrows*: `Option<&OsStr>` there,
// `Option<&str>` here, a view into the path's own bytes. They read those bytes
// through the pair a `&Path` is, so no copy is made and nothing outlives the
// literal they point into.
//
// `item.tar.gz` is the case a first-dot scan gets wrong: the stem and the
// extension are decided by the *last* dot.
use std::path::Path;

fn main() {
    let p = Path::new("probe/item.tar.gz");
    println!("name={:?}", p.file_name().and_then(|n| n.to_str()));
    println!("stem={:?}", p.file_stem().and_then(|n| n.to_str()));
    println!("ext={:?}", p.extension().and_then(|n| n.to_str()));
}
