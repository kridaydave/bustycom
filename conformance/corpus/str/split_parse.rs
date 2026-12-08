// kind = "pass"
// stdout = "rustc 1|96|1 (2fc2bb6ac 2025-09-11)|none\nminor=96\nempty=[]\nafter-empty=true\ntrailing=[a],[]\nmax=4294967295\nwide=65535\nsign=-42\njunk=true\n"
// exit = 0
//
// The shape a build script reads a toolchain version out of: split on a character,
// take the segments in order, and parse one of them as an integer. Every edge the
// split has is here — an empty string is one empty segment, a trailing separator
// answers one more empty segment, and a walked iterator answers `None`.
// ---
fn main() {
    let version = "rustc 1.96.1 (2fc2bb6ac 2025-09-11)";
    let mut pieces = version.split('.');
    let major = pieces.next().unwrap();
    let minor = pieces.next().unwrap();
    let patch = pieces.next().unwrap();
    match pieces.next() {
        Some(_) => println!("{}|{}|{}|some", major, minor, patch),
        None => println!("{}|{}|{}|none", major, minor, patch),
    }

    let parsed: u32 = minor.parse().unwrap();
    println!("minor={}", parsed);

    let mut empty = "".split(',');
    println!("empty=[{}]", empty.next().unwrap());
    println!("after-empty={}", empty.next().is_none());

    let mut trailing = "a.".split('.');
    let first = trailing.next().unwrap();
    let second = trailing.next().unwrap();
    println!("trailing=[{}],[{}]", first, second);

    let biggest: u32 = "4294967295".parse().unwrap();
    println!("max={}", biggest);
    let wide: u16 = "65535".parse().unwrap();
    println!("wide={}", wide);
    let signed: i32 = "-42".parse().unwrap();
    println!("sign={}", signed);
    let junk = "12x".parse();
    let refused: u32 = match junk {
        Ok(value) => value,
        Err(_) => 0,
    };
    println!("junk={}", refused == 0);
}
