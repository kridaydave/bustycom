// kind = "pass"
// stdout = "4\n8\n16\n32\n64\n"
// exit = 0
//
// Capacity doubles as the vector fills: 4, 8, 16, 32, 64, and a push that fits
// moves nothing, so a ladder that grew by a fixed step or rounded to a power of
// two at the first push would disagree here.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    let mut last = 0;
    let mut i = 0;
    while i < 40 {
        v.push(i);
        if v.capacity() != last {
            println!("{}", v.capacity());
            last = v.capacity();
        }
        i = i + 1;
    }
}
