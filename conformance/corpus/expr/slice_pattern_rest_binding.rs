// kind = "pass"
// stdout = "4 3\n1 0 2\n6\n"
// exit = 0
//
// `rest @ ..` binds the run the `..` stands for as a slice of its own, so its
// length is the value's length less the elements written around it — three here
// for a slice of four with one element named. The middle form counts the trailing
// element from the end of the value, not from the pattern.
// ---
fn main() {
    let v: &[u8] = &[4, 5, 6, 7];
    if let [head, rest @ ..] = v {
        println!("{} {}", head, rest.len());
    }
    let two: &[u8] = &[1, 2];
    match two {
        [a, mid @ .., z] => println!("{} {} {}", a, mid.len(), z),
        _ => println!("none"),
    }
    let arr = [10u8, 20, 30, 40];
    match arr {
        [first, .., last] => println!("{}", first + last - 44),
        _ => println!("none"),
    }
}
