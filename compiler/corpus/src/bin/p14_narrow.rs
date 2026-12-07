// The narrow integer types: arithmetic at every width below the machine word,
// unary negation, and printing (which widens each argument to the width `printf`
// reads from its varargs list). No expression here leaves its type's range.
fn main() {
    let a: i8 = 20;
    let b: i8 = 5;
    println!("{} {} {}", a + b, a - b, a * b);
    let c: u8 = 200;
    println!("{} {} {}", c + 55, c / 3, c % 7);
    let d: i16 = -30000;
    println!("{} {}", d / 7, d + 30000);
    let e: u16 = 65535;
    println!("{} {}", e / 2, e % 256);
    let f: u32 = 4000000000;
    println!("{} {}", f / 3, f - 1);
    let g: isize = -5;
    let h: usize = 12;
    println!("{} {} {}", g, h, g * g);
    let negated: i8 = -12;
    println!("{} {}", -negated, negated * 10);
}
