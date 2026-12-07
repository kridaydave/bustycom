// `main` is not allowed to take parameters: rustc's E0580.
fn main(argc: i32) {
    println!("{}", argc);
}
