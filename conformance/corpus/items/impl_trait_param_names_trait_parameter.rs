// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// The same scope reaches the other way: a trait's parameter, and the associated
// type it names, are in scope in a method's call-trait bound. `Visit<T: Source>`
// declares `fn run(&self, fold: impl Fn(T::Item) -> usize)`, and `T` there is the
// declaration's parameter rather than a name to look up in the crate root.
// ---
trait Source {
    type Item;
}

impl Source for u8 {
    type Item = u16;
}

trait Visit<T: Source> {
    fn run(&self, fold: impl Fn(T::Item) -> usize) -> usize;
}

struct Counter;

impl Visit<u8> for Counter {
    fn run(&self, fold: impl Fn(u16) -> usize) -> usize {
        let _ = self;
        fold(5u16)
    }
}

fn as_index(v: u16) -> usize {
    v as usize
}

fn main() {
    println!("{}", Counter.run(as_index));
}
