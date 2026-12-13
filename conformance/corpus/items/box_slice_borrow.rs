// kind = "pass"
// stdout = "4 30 100\n4 40\n3 7\n4 10 40\n"
// exit = 0
// ---
// A boxed slice borrowed where `&[u8]` is wanted. `&Box<[u8]>` is one word in this
// build — a reference to the two-word value the box holds — and `&[u8]` is those two
// words, so the coercion reads the pair out of the place the reference names. It is
// the borrow that is proven here, not a move: the box is read through again at the
// end of `main` and frees exactly once.
//
// Three positions exercise it, because a coercion reached by one path is not the
// same claim as one reached by every path: a `let` annotation, a call argument, and
// a *returned* view — `fn view(b: &Box<[u8]>) -> &[u8] { b }`. The return is the
// position that was silently wrong: `expect` kept the borrow's own type so a
// caller's coercion could build the view, and a return has no caller, so
// `fn view(v: &Vec<u8>) -> &[u8] { v }` handed back the one-word reference where two
// words were promised and printed a length of 0. The vector row is here as the
// control that the fix is the mechanism's and not the box's.
struct Sink {
    bytes: Box<[u8]>,
}

fn total(bytes: &[u8]) -> usize {
    let mut sum = 0;
    let mut i = 0;
    while i < bytes.len() {
        sum += bytes[i] as usize;
        i += 1;
    }
    sum
}

fn view(b: &Box<[u8]>) -> &[u8] {
    b
}

fn view_vec(v: &Vec<u8>) -> &[u8] {
    v
}

fn main() {
    let raw: &[u8] = &[10u8, 20, 30, 40];
    let sink = Sink { bytes: Box::from(raw) };
    let borrowed: &[u8] = &sink.bytes;
    println!("{} {} {}", borrowed.len(), borrowed[2], total(&sink.bytes));
    let seen = view(&sink.bytes);
    println!("{} {}", seen.len(), seen[3]);
    let words: Vec<u8> = vec![5u8, 6, 7];
    let read = view_vec(&words);
    println!("{} {}", read.len(), read[2]);
    println!("{} {} {}", sink.bytes.len(), sink.bytes[0], sink.bytes[3]);
}
