// kind = "pass"
// stdout = "20 20 20 8 1.5\n"
// exit = 0
//
// An index on a vector the statement built: the value takes a temporary place for
// the statement's length, and the read is the one an index of a bound vector already
// is. The array literal is the same rule, and a computed index goes through it too.
// ---
fn main() {
    assert_eq!(vec![10, 20, 30][1], 20);
    let at = vec![10, 20, 30][1];
    let array = [10, 20, 30][1];
    let i = 4;
    println!("{} {} {} {} {}", at, array, vec![10, 20, 30][1], vec![7, 8, 9][i - 3], vec![1.5, 2.5][0]);
}
