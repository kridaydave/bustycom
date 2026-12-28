// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// `Iterator::by_ref` walks a user iterator through `&mut`, so an adaptor chain
// can consume a prefix without moving the binding
// ---
struct It { n: u8 }
impl Iterator for It {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        if self.n > 0 {
            self.n -= 1;
            Some(self.n)
        } else {
            None
        }
    }
}
fn main() {
    let mut it = It { n: 3 };
    let v: Vec<u8> = it.by_ref().take(2).collect();
    println!("{}", v.len());
}
