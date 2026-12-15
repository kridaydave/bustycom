// kind = "pass"
// stdout = "false true false\n"
// exit = 0
// ---
// A raw pointer is not a reference: `PartialEq for *const T` compares the two
// addresses, so one byte into an array is not the element at its start and the
// first element is itself. The same program written with references would be
// `true true false` — the pointees' equality — which is what tells the two types
// apart after both have been lowered to one word.
fn main() {
    let arr = [10u8, 20];
    let p: *const u8 = &arr[0] as *const u8;
    let q: *const u8 = &arr[1] as *const u8;
    let same: *const u8 = &arr[0] as *const u8;
    println!("{} {} {}", p == q, p == same, p != same);
}
