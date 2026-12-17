// kind = "pass"
// stdout = "moved 2 left 0\n7 2 0 two\nend\ndrop x 1\ndrop y 2\n"
// exit = 0
//
// An element that owns a buffer survives the drain: the answer owns it, and it is
// released where the answer is — after the receiver, emptied to a length of zero,
// has given up nothing of it. A struct's field is a place like a binding, so a
// drain reached through `h.v` empties it in place and `h.tag` is untouched.
// ---
struct D {
    name: String,
    n: i64,
}
impl Drop for D {
    fn drop(&mut self) {
        println!("drop {} {}", self.name.as_str(), self.n);
    }
}

struct Holder {
    v: Vec<String>,
    tag: i64,
}

fn main() {
    // The drained elements are the answer's, released where it is released —
    // after the receiver's own buffer has already gone quiet.
    let mut v: Vec<D> = Vec::new();
    v.push(D { name: String::from("x"), n: 1 });
    v.push(D { name: String::from("y"), n: 2 });
    let moved: Vec<D> = v.drain(..).collect();
    println!("moved {} left {}", moved.len(), v.len());
    // A field of a struct is a place like a binding: the drain empties it in place.
    let mut h = Holder { v: Vec::new(), tag: 7 };
    h.v.push(String::from("one"));
    h.v.push(String::from("two"));
    let got: Vec<String> = h.v.drain(..).collect();
    println!("{} {} {} {}", h.tag, got.len(), h.v.len(), got[1].as_str());
    println!("end");
}
