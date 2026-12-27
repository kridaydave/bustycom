// kind = "pass"
// stdout = "9\n"
// exit = 0
// ---
//
// `Vec::last_mut`: the niche `Option<&mut T>` over the last element; writing
// through the returned reference updates the vector.
fn main() {
    let mut v: Vec<i32> = vec![1, 2, 3];
    if let Some(x) = v.last_mut() {
        *x = 9;
    }
    println!("{}", v[2]);
}
