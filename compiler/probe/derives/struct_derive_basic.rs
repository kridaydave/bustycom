// The three derives a program reaches for first, over one plain struct.
#[derive(Debug, Clone, PartialEq)]
struct Version {
    major: u8,
    minor: u8,
}
fn main() {
    let a = Version { major: 1, minor: 2 };
    let b = a.clone();
    println!("{:?} {}", a, a == b);
    println!("{}", a == Version { major: 1, minor: 10 });
}
