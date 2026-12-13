// A vector's length read where the vector was written: `vec![1, 2].len()` and
// `vec![9].is_empty()` build the vector, read one word of it, and release it where
// the statement ends — the same three words a bound vector's `len()` reads.
fn main() {
    assert_eq!(vec![1, 2].len(), 2);
    let bound = vec![1, 2].len();
    let nested = { vec![1, 2, 3].len() };
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    println!("{} {} {} {}", bound, nested, v.is_empty(), vec![9].is_empty());
}
