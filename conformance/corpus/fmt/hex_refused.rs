// kind = "refuse"
// code = "BUSTY002"
// stdout = "ff\n"
// exit = 0
//
// A format spec this build does not implement (`{:x}`) is refused by name rather
// than printed in the default form: the placeholder's flag changes the bytes, and
// `compiler/corpus/README.md` names the divergence.
// ---
fn main() {
    println!("{:x}", 255);
}
