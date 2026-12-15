// kind = "refuse"
// code = "BUSTY002"
// stdout = "avx2\n"
// exit = 0
// phrase = "which CPU features it has"
//
// A run-time CPU-feature query. rustc runs it and prints `avx2` on a machine that
// has it; this build has no detection runtime, and answering `false` here would
// print `portable` — a different program from the one rustc runs. So the query is
// refused by name rather than settled at compile time.
// ---
fn main() {
    if std::is_x86_feature_detected!("avx2") {
        println!("avx2");
    } else {
        println!("portable");
    }
}
