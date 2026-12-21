// kind = "pass"
// stdout = "297 3 3\n"
// exit = 0
//
// `chars.next()` in a `while let` head and `chars.next()` again after the loop:
// rustc's `Iterator` is `&mut self`, so an adapter reached twice is two exclusive
// borrows of `chars` a loop apart. The first borrow ends where the call does, which
// is what non-lexical lifetimes say and what the borrow checker has to say too.
// ---
fn main() {
    let mut chars = "abcdef".char_indices();
    let mut total = 0usize;
    let mut steps = 0usize;
    while let Some((i, ch)) = chars.next() {
        total += i + ch as usize;
        steps += 1;
        if steps > 2 {
            break;
        }
    }
    println!("{} {} {}", total, steps, chars.next().map(|(i, _)| i).unwrap_or(9));
}
