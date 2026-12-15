// Refused by name. (rustc prints `avx2` on a machine that has it.)
//
// `is_x86_feature_detected!` asks the machine the program *runs* on, so the answer
// is not a fact about this build: rustc expands it into a `std_detect` query cached
// once per process. A compiler that settled it here would be answering for whichever
// host compiled the crate, and `false` is as wrong as `true` for a program that
// prints it, so the query is refused rather than guessed.
fn dispatch() -> bool {
    std::is_x86_feature_detected!("avx2")
}

fn main() {
    if dispatch() {
        println!("avx2");
    } else {
        println!("portable");
    }
}
