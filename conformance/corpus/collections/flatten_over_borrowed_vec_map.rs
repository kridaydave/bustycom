// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
//
// `Flatten<Iter<Vec<OsString>>>` hands `&OsString`: the flattened inner is a
// borrowed sequence, so its items are references. Mapping them through
// `OsString::as_os_str` yields `&OsStr`. clap_builder's `RawValues` is this shape.
fn main() {
    let raws: Vec<Vec<std::ffi::OsString>> = vec![vec![std::ffi::OsString::from("a")]];
    let values = raws.iter().flatten();
    let w: Vec<&std::ffi::OsStr> = values.map(std::ffi::OsString::as_os_str).collect();
    println!("{}", w.len());
}
