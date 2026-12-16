// kind = "error"
// code = "E0277"
// ---
// A bare `[u8]` is unsized: rustc refuses it at `size_of`'s implicit `T: Sized`
// with E0277, and the reference spelling `&[u8]` is the one that has a width (16,
// `layout_of_fat_pointers.rs`). Before the spelling carried its `&`, this build
// read `[u8]` as the two-word slice and printed `16` for a program rustc rejects.
fn main() {
    println!("{}", std::mem::size_of::<[u8]>());
}
