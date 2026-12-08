// A method's own bound is asked of the type the call settled it to: `bool` is not
// `Integer`, so the call that passes one does not compile (rustc's E0277).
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
    println!("{}", buffer.format(true));
}
