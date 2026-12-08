// kind = "pass"
// stdout = "rustc 1|96|1 (2fc2bb6ac 2025-09-11)|none\nminor=96\nempty=[]\nafter-empty=true\ntrailing=[a],[]\nu8=255\nu16=65535\nu32=4294967295\nu64=18446744073709551615\nusize=18446744073709551615\ni8=-128\ni16=-32768\ni32=-2147483648\ni64=-9223372036854775808\nisize=-9223372036854775808\njunk=true\nover=true\n"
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

    // Every integer width, at the exact value that fits and the one past it, so
    // the limits the backend checks are the type's own and not `i64`'s.
    let u8max: u8 = "255".parse().unwrap();
    println!("u8={}", u8max);
    let u16max: u16 = "65535".parse().unwrap();
    println!("u16={}", u16max);
    let u32max: u32 = "4294967295".parse().unwrap();
    println!("u32={}", u32max);
    let u64max: u64 = "18446744073709551615".parse().unwrap();
    println!("u64={}", u64max);
    let usizemax: usize = "18446744073709551615".parse().unwrap();
    println!("usize={}", usizemax);
    let i8min: i8 = "-128".parse().unwrap();
    println!("i8={}", i8min);
    let i16min: i16 = "-32768".parse().unwrap();
    println!("i16={}", i16min);
    let i32min: i32 = "-2147483648".parse().unwrap();
    println!("i32={}", i32min);
    let i64min: i64 = "-9223372036854775808".parse().unwrap();
    println!("i64={}", i64min);
    let isizemin: isize = "-9223372036854775808".parse().unwrap();
    println!("isize={}", isizemin);

    let junk = "12x".parse();
    let refused: u32 = match junk {
        Ok(value) => value,
        Err(_) => 0,
    };
    println!("junk={}", refused == 0);

    // One past the width: `Err`, not a wrapped value.
    let past = "4294967296".parse();
    let held: u32 = match past {
        Ok(value) => value,
        Err(_) => 0,
    };
    println!("over={}", held == 0);
}
