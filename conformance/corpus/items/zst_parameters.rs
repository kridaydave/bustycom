// kind = "pass"
// stdout = "42\n7\n42\n9\n"
// exit = 0
//
// A parameter of a zero-sized type is passed as nothing: one parameter, two of them
// beside a sized one, a generic instantiated at a zero-sized argument, and a method
// taking `self` by value where `Self` is zero-sized — which is the shape `anstyle`'s
// `Reset::render` writes. Each line is a value, so a parameter that took a slot and
// shifted the next one computes a wrong answer rather than printing something plausible.
// ---
#[derive(Copy, Clone)]
struct Reset;

fn take(r: Reset, x: u8) -> u8 {
    let Reset = r;
    x + 1
}

fn two(a: Reset, b: Reset, x: i32) -> i32 {
    let _ = a;
    let _ = b;
    x * 2
}

fn generic<T>(x: T, y: u8) -> u8 {
    let _ = x;
    y + 1
}

impl Reset {
    fn render(self) -> u8 {
        7
    }
}

fn main() {
    println!("{}", take(Reset, 41));
    println!("{}", Reset.render());
    println!("{}", generic(Reset, 41));
    let t: (Reset, u8) = (Reset, 9);
    println!("{}", t.1);
}
