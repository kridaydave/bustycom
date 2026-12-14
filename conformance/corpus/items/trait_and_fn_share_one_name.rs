// kind = "pass"
// stdout = "8\n3\n"
// exit = 0
//
// A trait and a function of one name in one module. The trait is a type and the
// function is a value, so `Marker(4)` resolves in the value namespace to the
// function while `Marker` alone still names the trait in a bound. Resolving the
// call through the type namespace instead refused this legal program as a
// surface this build does not implement.
// ---
trait Marker {
    fn value(&self) -> u8;
}

struct Loaded {
    n: u8,
}

impl Marker for Loaded {
    fn value(&self) -> u8 {
        self.n
    }
}

fn Marker(x: u8) -> u8 {
    x * 2
}

fn doubled<T: Marker>(item: &T) -> u8 {
    item.value()
}

fn main() {
    println!("{}", Marker(4));
    println!("{}", doubled(&Loaded { n: 3 }));
}
