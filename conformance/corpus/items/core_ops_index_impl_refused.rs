// kind = "refuse"
// code = "BUSTY002"
// stdout = "7\n"
// exit = 0
//
// The other side of the same line: `Index` lives in `core::ops` beside the ten
// arithmetic traits and is not one of them, so an impl of it is refused by the
// module it is written from. rustc compiles this program, so the case asks for a
// surface refusal rather than an error — and says which item the compiler is
// missing (`Index`) rather than that no such trait exists.
// ---
struct S(u8);

impl core::ops::Index<usize> for S {
    type Output = u8;
    fn index(&self, at: usize) -> &u8 {
        &self.0
    }
}

fn main() {
    println!("{}", S(7)[0]);
}
