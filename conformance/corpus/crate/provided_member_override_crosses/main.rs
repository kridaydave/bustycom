// kind = "pass"
// stdout = "30 30 30\n"
// exit = 0
//
// A member a dependency's declaration provides a body for, which its `impl` writes
// its own body for: the body that runs is the dependency's own, so both of this
// build's UFCS spellings dispatch through the row its image carries, exactly as the
// method spelling does.
//
// The three lines are the method spelling first, then the two trait paths, because
// a build that answered one and refused the others is the shape this case exists to
// separate.
// ---
use helper::Thrice;

fn main() {
    println!("{} {} {}", "x".thrice(), helper::Thrice::thrice("x"), <str as helper::Thrice>::thrice("x"));
}
