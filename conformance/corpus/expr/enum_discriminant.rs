// kind = "pass"
// stdout = "7 6 12 11\n-3 4\n-4\n"
// exit = 0
//
// An explicit discriminant *is* the variant's tag: `E::B as u8` answers the value
// written rather than the variant's position, a variant that writes none carries
// the previous value plus one, a negative one keeps its sign, and the cast of a
// unit-only enum is a read of the tag — which is the only cast rustc allows an
// enum.
// ---
#[repr(u8)]
enum E {
    A = 1,
    B = 7,
}

enum T {
    A = 5,
    B,
    C = 11,
    D,
}

enum N {
    Low = -3,
    High = 4,
}

enum One {
    Only = -4,
}

fn main() {
    println!("{} {} {} {}", E::B as u8, T::B as i32, T::D as i32, T::C as i32);
    println!("{} {}", N::Low as i32, N::High as i32);
    println!("{}", One::Only as i32);
}
