// kind = "pass"
// stdout = "boxed 0\nguard ran\nbox ended\nbefore drop\nguard ran\nafter drop\narray box made\nguard ran\nguard ran\narray box ended\nsmall 1\nsmall ran 4\nsmall ended\ndone\n"
// exit = 0
//
// `Box<Guard>`: the destructor of what the box points at, with no allocation behind
// it. This is the other half of #1183's rule — a zero-sized *storage* is nothing and
// must not be freed, while its *destructor* still has to run — and both halves are
// here, in one case.
//
// `Box::new(Guard)` stores the alignment word as the object's address, exactly as
// rustc's `Dangling` does; the release now runs `Guard::drop` at that word and skips
// the `free`. `Box<[Guard; 2]>` is the array form, and `Box<Small>` beside them is
// the control with one byte to free: its destructor runs *and* its block goes back,
// so a `free` that stopped happening would show up here as a leak rather than a
// crash. Valgrind on the built binary: 0 errors, 0 bytes in use at exit.
// ---
struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        println!("guard ran");
    }
}

struct Small {
    n: u8,
}

impl Drop for Small {
    fn drop(&mut self) {
        println!("small ran {}", self.n);
    }
}

fn main() {
    {
        let boxed = Box::new(Guard);
        println!("boxed {}", std::mem::size_of_val(&*boxed));
    }
    println!("box ended");
    {
        let b = Box::new(Guard);
        println!("before drop");
        std::mem::drop(b);
        println!("after drop");
    }
    {
        let owned = Box::new([Guard, Guard]);
        println!("array box made");
    }
    println!("array box ended");
    {
        let small = Box::new(Small { n: 4 });
        println!("small {}", std::mem::size_of_val(&*small));
    }
    println!("small ended");
    println!("done");
}
