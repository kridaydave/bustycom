// kind = "pass"
// stdout = "freed string x\nfreed vec 3\nhi 7\nfreed box\nfreed unused 4\nend\n"
// exit = 0
//
// The four owning shapes a `drop` call has to release where it stands — a
// `String`, a `Vec`, a `Box<dyn Trait>` and a value nothing reads afterwards — all
// in one program, each printing from its own `Drop` impl before the line after the
// call runs. A build that released them at the end of the block would print every
// one of these after `end`.
// ---
trait Greet {
    fn hi(&self) -> u8;
}

struct Holder {
    text: String,
    items: Vec<u8>,
}

impl Drop for Holder {
    fn drop(&mut self) {
        println!("freed string {}", self.text);
        println!("freed vec {}", self.items.len());
    }
}

struct Boxed;

impl Greet for Boxed {
    fn hi(&self) -> u8 {
        7
    }
}

impl Drop for Boxed {
    fn drop(&mut self) {
        println!("freed box");
    }
}

struct Unused(u8);

impl Drop for Unused {
    fn drop(&mut self) {
        println!("freed unused {}", self.0);
    }
}

fn main() {
    let h = Holder { text: String::from("x"), items: vec![1u8, 2, 3] };
    drop(h);
    let b: Box<dyn Greet> = Box::new(Boxed);
    println!("hi {}", b.hi());
    std::mem::drop(b);
    let never_read_again = Unused(4);
    drop(never_read_again);
    println!("end");
}
