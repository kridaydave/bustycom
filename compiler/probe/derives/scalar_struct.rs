// Every derive over a struct of scalars: Debug, Clone, PartialEq, Ord, Hash, Default.
use std::collections::BTreeMap;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
struct Version {
    major: u8,
    minor: u8,
}
fn main() {
    let a = Version { major: 1, minor: 2 };
    let b = a.clone();
    println!("{:?} {}", a, a == b);
    println!("{} {}", a < Version { major: 1, minor: 10 }, a > Version::default());
    let mut versions = BTreeMap::new();
    versions.insert(a.clone(), "one");
    versions.insert(Version::default(), "zero");
    for (k, v) in &versions {
        println!("{:?} {v}", k);
    }
    println!("{:?}", Version::default());
}
