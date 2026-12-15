// kind = "pass"
// stdout = "hi bye 5\nhi bye 5\nhi 2\n[1, 2] 3 4\nhi bye\nhi bye\n2 1 2\n"
// exit = 0
//
// A nested pattern element that owns a buffer, taken by value out of the value it
// was matched against. `let ((a, b), c)` over `((String, String), i32)` used to
// print its line and then die with `free(): double free detected in tcache 2`: the
// element was read into its own local, and the slot it was read from was never
// emptied, so the source and the binding each released the same two buffers. Over
// a temporary the reads themselves came out of the freed memory.
//
// Every shape that reaches an element owning a buffer is here, in a `let`, in a
// `match` and in a `let ... else`: a tuple element, a struct element, a `Vec`
// element, a `Some` payload tuple, and an array of `String`s. Every line is what
// rustc prints, and the binary exits 0.
// ---
struct P {
    x: String,
}

fn main() {
    let t = ((String::from("hi"), String::from("bye")), 5);
    let ((a, b), c) = t;
    println!("{} {} {}", a, b, c);
    let ((d, e), f) = ((String::from("hi"), String::from("bye")), 5);
    println!("{} {} {}", d, e, f);
    let pair = (P { x: String::from("hi") }, 2);
    let (P { x }, n) = pair;
    println!("{} {}", x, n);
    let held = ((vec![1u8, 2], 3), 4);
    let ((v, w), y) = held;
    println!("{:?} {} {}", v, w, y);
    let o: Option<(String, String)> = Some((String::from("hi"), String::from("bye")));
    match o {
        Some((p, q)) => println!("{} {}", p, q),
        None => println!("none"),
    }
    let r: Option<(String, String)> = Some((String::from("hi"), String::from("bye")));
    let Some((s, u)) = r else { return };
    println!("{} {}", s, u);
    let arr = (([String::from("aa"), String::from("bbb")], 1), 2);
    let ((k, m), z) = arr;
    println!("{} {} {}", k[0].len(), m, z);
}
