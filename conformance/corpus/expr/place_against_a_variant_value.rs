// kind = "pass"
// stdout = "true false\ntrue false\ntrue false\ntrue false\n"
// exit = 0
// ---
#[derive(Clone, PartialEq, PartialOrd)]
enum E { A, B }

struct S { x: u8 }

impl PartialEq for S {
    fn eq(&self, other: &S) -> bool { self.x == other.x }
}

impl E {
    fn is_a(&self) -> bool { *self == E::A }
    fn is_a_written_right(&self) -> bool { E::A == *self }
    fn below(&self) -> bool { *self < E::B }
}

impl S {
    fn is_one(&self) -> bool { S { x: 1 } == *self }
}

fn main() {
    println!("{} {}", E::A.is_a(), E::B.is_a());
    println!("{} {}", E::A.is_a_written_right(), E::B.is_a_written_right());
    println!("{} {}", E::A.below(), E::B.below());
    println!("{} {}", S { x: 1 }.is_one(), S { x: 2 }.is_one());
}
