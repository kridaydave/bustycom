// kind = "pass"
// stdout = "41 42\n"
// exit = 0
//
// `include!(concat!("part_", "one.rs"))` names its file by folding a `concat!`,
// which is the argument shape a build script's generated code arrives in. The
// folded path has to resolve like the one literal it equals.
// ---
include!(concat!("part_", "one.rs"));

fn main() {
    println!("{} {}", PAIR[0], PAIR[1]);
}
