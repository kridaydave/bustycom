//! The binary names no map at all: every map call is the library's.
fn main() {
    println!("{} {}", tally::count_words("a", "b"), tally::total("a", "b"));
    println!("{}", tally::by_key("first", "second"));
}
