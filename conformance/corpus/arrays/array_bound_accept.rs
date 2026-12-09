// kind = "pass"
// stdout = "1 2 3\n"
// exit = 0
// ---
// The shared bound's accept side, written at all four places a length goes: a
// `let` annotation, a struct field, a parameter type and a repeat. A ceiling
// tightened on any one of them — the shapes this PR had to be taught one at a
// time — refuses this program, so the four cannot drift apart again.
//
// The length is small on purpose: this case is about the four places agreeing,
// not about the ceiling. It carried 65535 and spent its build budget zeroing a
// 64 kB array four times, which on a shared host turned into a timeout that read
// as a broken case. `literal_at_bound.rs` and `repeat_boundary.rs` keep the big
// numbers, because there the number is the test.
struct Buf {
    a: [i8; 3],
}

fn first(b: &Buf) -> i8 {
    b.a[0]
}

fn head(a: [i8; 3]) -> i8 {
    a[0]
}

fn main() {
    let a: [i8; 3] = [1; 3];
    let b = Buf { a: [2; 3] };
    let c = head([3; 3]);
    println!("{} {} {}", a[0], first(&b), c);
}
