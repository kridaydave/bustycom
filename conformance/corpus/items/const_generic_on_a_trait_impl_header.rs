// kind = "pass"
// stdout = "3 9\n5 0\n"
// exit = 0
//
// A const generic on the *header of a trait impl*: `impl<const N: usize> Size for
// Tally<N>`. The header's parameter is the impl's own, and the method body reads it
// as a value (`N`), so a build that dropped the parameter from the header would
// have no `N` to answer 3 or 5 with. Two instantiations are constructed with a
// turbofish so the impl is selected by the argument and not by inference.
// ---
struct Tally<const N: usize> {
    value: usize,
}

trait Size {
    fn size(&self) -> usize;
}

impl<const N: usize> Size for Tally<N> {
    fn size(&self) -> usize {
        N
    }
}

fn main() {
    let three = Tally::<3> { value: 9 };
    let five = Tally::<5> { value: 0 };
    println!("{} {}", three.size(), three.value);
    println!("{} {}", five.size(), five.value);
}
