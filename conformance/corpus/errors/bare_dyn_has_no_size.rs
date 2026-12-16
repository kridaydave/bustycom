// kind = "error"
// code = "E0277"
// ---
// A bare `dyn Trait` is unsized too, and it was the worse of the two answers:
// this build gave it the zero its object *type* is — the pointee's layout in
// place of the pointer's — so a program rustc refuses printed `0`. rustc refuses
// it at `size_of`'s implicit `T: Sized` with E0277; `&dyn Trait` is the 16-byte
// object (`layout_of_fat_pointers.rs`).
trait Measured {
    fn width(&self) -> usize;
}

fn main() {
    println!("{}", std::mem::size_of::<dyn Measured>());
}
