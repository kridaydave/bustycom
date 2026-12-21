// kind = "pass"
// stdout = "7 9\n"
// exit = 0
//
// The row that decides whether the fix is a fix or a licence: an impl that **writes** the
// body answers its own, `9`, through the same qualified path, while one that leaves it out
// answers the declaration's `7`. A build that emitted the default unconditionally would
// print `7 7` here.
// ---
struct Thing;
struct Other;

trait Show {
    fn show(&self) -> u8 {
        7
    }
}

impl Show for Thing {}

impl Show for Other {
    fn show(&self) -> u8 {
        9
    }
}

fn main() {
    println!("{} {}", Show::show(&Thing), Show::show(&Other));
}
