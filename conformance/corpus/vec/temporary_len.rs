// kind = "pass"
// stdout = "2 3 false 3\n"
// exit = 0
//
// A vector whose length is read where it was written: `vec![1, 2].len()` builds
// the vector, reads one word of it and releases it where the statement ends.
// Nothing is bound, so every receiver here is a value rather than a place, and
// the length of one is the same word a bound vector's is.
// ---
fn main() {
    assert_eq!(vec![1, 2].len(), 2);
    let bound = vec![1, 2].len();
    let nested = { vec![1, 2, 3].len() };
    println!("{} {} {} {}", bound, nested, vec![9].is_empty(), vec![7, 8, 9].len());
}
