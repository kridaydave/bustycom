// kind = "pass"
// stdout = ""
// exit = 101
//
// A generic body with a **run-time panic site**, called across a crate boundary.
// A body whose statement can end the process was withheld (`a body with a run-time
// panic site`), which is where `zmij`'s `Buffer::format_finite` stops; the site is
// now a record in the side file, carrying the message the library wrote and the
// place the library's own driver resolved for it.
//
// The place is the one thing a dependent cannot invent — it is a fact about the
// library's source — so it crosses with the body rather than being printed as a
// null pointer in the frame.
// ---
fn main() {
    println!("{}", helper::magnitude(11u8));
}
