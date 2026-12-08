// kind = "pass"
// stdout = "1 2 3\n"
// exit = 0
// ---
// The shared bound's accept side, written at all four places a length goes: a
// `let` annotation, a struct field, a parameter type and a repeat. A ceiling
// tightened on any one of them — the shapes this PR had to be taught one at a
// time — refuses this program, so the four cannot drift apart again.
struct Buf {
    a: [i8; 65535],
}

fn first(b: &Buf) -> i8 {
    b.a[0]
}

fn head(a: [i8; 65535]) -> i8 {
    a[0]
}

fn main() {
    let a: [i8; 65535] = [1; 65535];
    let b = Buf { a: [2; 65535] };
    let c = head([3; 65535]);
    println!("{} {} {}", a[0], first(&b), c);
}
