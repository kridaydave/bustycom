// `Vec::drain` in its four ordinary shapes: a bounded range collected into a
// vector, the whole vector (`..`), an inclusive end walked by a `for`, and an open
// start over elements that own a buffer. rustc's `Drain` takes each element out as
// it is walked; this build writes that materialisation where the call is, so each
// line below is the same buffer in the same order, and the vector keeps what the
// range left out.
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
