// kind = "pass"
// stdout = "24 4999 true\n"
// exit = 0
// ---
// The release of a vector of nothing frees no buffer, because none was ever
// allocated: five thousand pushes and a `reserve` of a hundred ask for no capacity
// at all, and the drop is the length going out of scope. The obligation the corpus
// cannot see is the free, which is checked under valgrind.
struct Marker;

fn main() {
    let mut values: Vec<Marker> = Vec::new();
    values.reserve(100);
    for _ in 0..5000 {
        values.push(Marker);
    }
    let popped = values.pop();
    println!("{} {} {}", std::mem::size_of_val(&values), values.len(), popped.is_some());
}
