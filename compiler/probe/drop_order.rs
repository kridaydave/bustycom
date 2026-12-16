// Two values with a destructor, in and out of an inner scope: what drops, when.
struct Noisy(&'static str);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let _outer = Noisy("outer");
    {
        let _inner = Noisy("inner");
        println!("inside");
    }
    let _last = Noisy("last");
    println!("end");
}
