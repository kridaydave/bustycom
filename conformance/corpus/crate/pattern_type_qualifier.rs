// kind = "error"
// code = "E0599"
//
// A pattern qualified with a type that has no such associated item: `E0599`, where a
// module qualifier is `E0531` and a name that resolves to nothing is `E0433`.
// ---
struct S;

fn main() {
    println!("{}", match 1 {
        S::A => 1,
        _ => 2,
    });
}
