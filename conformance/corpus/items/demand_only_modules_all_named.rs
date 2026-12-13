// kind = "pass"
// stdout = "a/b 9 1 1\n"
// exit = 0
//
// Every demand-only module named in one program: the splice keeps a module when
// the crate's own words name something it declares, and a rule that read the
// crate by file name rather than by file id kept none of them for a root piped
// in on stdin — `an import of std::path is not implemented`. The stdin route is
// `crates/busty-driver/tests/stdin_crate.rs`'s; this is the fragment's own file
// route, so a module that stopped splicing fails here as well.
// ---
use std::cell::Cell;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

fn main() {
    let c = Cell::new(3u64);
    c.set(9);
    let mut m: HashMap<u64, u64> = HashMap::new();
    m.insert(1, 2);
    println!("{} {} {} {}", Path::new("a/b").display(), c.get(), Duration::from_millis(1500).as_secs(), m.len());
}
