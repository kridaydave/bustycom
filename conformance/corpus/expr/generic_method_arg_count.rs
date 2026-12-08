// kind = "error"
// code = "E0107"
// stdout = ""
// exit = 0
//
// A turbofish names every one of the method's own parameters and no more: two
// written for a method that declares one is rustc's arity error, not a silent
// choice.
// ---
trait Integer: Copy {
    fn rank(self) -> usize;
}

impl Integer for u8 {
    fn rank(self) -> usize {
        self as usize
    }
}

struct Buffer {
    touched: u8,
}

impl Buffer {
    fn format<I: Integer>(&mut self, i: I) -> usize {
        self.touched = 1;
        i.rank()
    }
}

fn main() {
    let mut buffer = Buffer { touched: 0 };
    println!("{}", buffer.format::<u8, u64>(1u8));
}
