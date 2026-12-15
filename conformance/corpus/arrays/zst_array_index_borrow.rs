// kind = "pass"
// stdout = "4 5\n"
// exit = 0
// ---
// `&a[i]` over a zero-sized element is a thin pointer to a place with no bytes: the
// method called through it reads nothing, and the address is the array's own. The
// bound is still checked, which the panic-free `a[1]` of a three-element array is
// not a test of — the `len` beside it is what makes the row about the borrow.
struct Marker;

impl Marker {
    fn touch(&self) -> i32 {
        4
    }
}

fn main() {
    let values = [Marker, Marker, Marker];
    let second: &Marker = &values[1];
    let mut counted = 5;
    counted -= 0;
    println!("{} {}", second.touch(), counted);
}
