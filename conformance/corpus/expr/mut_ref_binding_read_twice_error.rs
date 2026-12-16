// kind = "error"
// code = "E0382"
//
// A `&mut` binding read as a value is *moved*, not copied: the two words are the
// exclusive claim on the place, and a second owner of them is two live `&mut`
// naming it, which rustc's E0382 refuses at the second read. The two cases beside
// this one are the other half of the same model — an argument and a returned value
// *reborrow*, so the same binding read twice there is legal.
// ---
fn main() {
    let mut n = 1i64;
    let r = &mut n;
    let a = r;
    let b = r;
    println!("{} {}", *a, *b);
}
