// kind = "pass"
// stdout = "generic\nbuffer freed\n"
// exit = 0
//
// `BufReader::into_inner`: a method that takes `self` by value and hands one of
// its fields out, over a type whose other field owns a buffer. That is
// `std::io::BufReader<R>::into_inner(self) -> R` with its `buf: Vec<u8>` beside
// the reader, and `TcpStream`/`JoinHandle` shapes in every crate that has one.
//
// The second line is what makes it more than a compile: the buffer the parent
// still owned is released by the parent's own release, and a build that skipped
// the whole parent to avoid running the reader's destructor would leak it.
// ---
struct Inner {
    text: String,
}

struct Wrapper<R> {
    inner: R,
    buffer: Vec<u8>,
}

impl<R> Wrapper<R> {
    fn into_inner(self) -> R {
        self.inner
    }
}

fn main() {
    let w = Wrapper { inner: Inner { text: String::from("generic") }, buffer: vec![0u8; 4] };
    let inner = w.into_inner();
    println!("{}", inner.text);
    println!("buffer freed");
}
