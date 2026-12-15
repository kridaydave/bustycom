// kind = "pass"
// stdout = "Empty\nText(\"hi\")\ntrue\n"
// exit = 0
//
// A lifetime parameter is the other half of the path a mark's answer is spelled
// with: `Borrowed<'a>` cannot appear in an expression either, and the enum's own
// name takes the argument from the impl's return type exactly as it does for a
// type parameter. The row exists beside the generic one because the two
// arguments travel by different routes, and a spelling that only dropped type
// arguments would pass one and fail the other.
// ---
#[derive(Debug, Default, PartialEq)]
enum Borrowed<'a> {
    #[default]
    Empty,
    Text(&'a str),
}

fn main() {
    let empty: Borrowed = Borrowed::default();
    let text = Borrowed::Text("hi");
    println!("{:?}", empty);
    println!("{:?}", text);
    println!("{}", empty == Borrowed::Empty);
}
