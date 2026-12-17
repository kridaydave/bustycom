// kind = "pass"
// stdout = "7\n5 0\n"
// exit = 0
// ---
fn moving<T>(x: T) -> T { x }

fn main() {
    let mut buffer = [0u8; 8];
    let mut out: &mut [u8] = &mut buffer;
    out = &mut moving(out)[1..];
    println!("{}", out.len());
    out = &mut moving(out)[2..];
    println!("{} {}", out.len(), out[0]);
}
