// kind = "pass"
// stdout = "[2, 3] [1, 4, 5, 6, 7, 8]\n[1, 4, 5, 6, 7, 8] []\n1\n2\n[3, 4, 5]\n[\"b\", \"c\"] [\"a\"]\n"
// exit = 0
// ---
// `Vec::drain`: a bounded range, the whole vector (`..`), an inclusive end
// (`..=1`) walked by a `for`, and an open start (`1..`) over elements that own a
// buffer.
//
// rustc hands back a `Drain` that takes each element out of the vector as it is
// walked. This build's iterator model is the sequence a chain materialises, so the
// drain is that materialisation written where the call is: the range's front comes
// out of the vector one element at a time into a fresh buffer, which is what a
// `collect` or a `for` over the `Drain` reads, and the vector keeps everything
// outside the range in order. A range bound to a name is refused by name rather
// than guessed at, and the drain is materialised where it is written, so a program
// that borrows it lazily is not a shape this pins.
fn main() {
    let mut v: Vec<i32> = (1..=8).collect();
    let taken: Vec<i32> = v.drain(1..3).collect();
    println!("{:?} {:?}", taken, v);

    let all: Vec<i32> = v.drain(..).collect();
    println!("{:?} {:?}", all, v);

    let mut w = vec![1, 2, 3, 4, 5];
    for x in w.drain(..=1) {
        println!("{}", x);
    }
    println!("{:?}", w);

    let mut words: Vec<String> = vec![String::from("a"), String::from("b"), String::from("c")];
    let tail: Vec<String> = words.drain(1..).collect();
    println!("{:?} {:?}", tail, words);
}
