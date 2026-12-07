// kind = "pass"
// stdout = "0\n3\n6\n9\n"
// exit = 0
// ---
// `[value; N]`, filled in by index.
fn main() {
    let mut buf = [0; 4];
    let mut i = 0;
    while i < 4 {
        buf[i] = i * 3;
        i = i + 1;
    }
    let mut j = 0;
    while j < 4 {
        println!("{}", buf[j]);
        j = j + 1;
    }
}
