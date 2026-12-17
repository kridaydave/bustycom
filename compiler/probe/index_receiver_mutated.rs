// A `&mut self` method's receiver is the element where it sits, so an index
// receiver is a write through it: `push_str` and `push` append into the element
// the sequence holds, and the growth past the original capacity is what a
// read-and-store lowering would get wrong first. The last block is the control —
// the element is read back after the appends and its length printed, so a build
// that appended into a copy prints the short string.
fn main() {
    let mut words: Vec<String> = vec![String::from("ab"), String::from("cde")];
    words[0].push_str("cd");
    words[1].push('!');
    println!("{} {} {}", words[0], words[1], words[0].len());
    words[0].push_str(" and a tail long enough that the buffer has to grow");
    println!("{}", words[0]);
    let mut arr: [String; 2] = [String::from("p"), String::from("q")];
    arr[1].push_str("q");
    println!("{} {}", arr[0], arr[1]);
    let mut boxed: Box<Vec<String>> = Box::new(vec![String::from("xy")]);
    (*boxed)[0].push_str("z");
    println!("{}", (*boxed)[0]);
}
