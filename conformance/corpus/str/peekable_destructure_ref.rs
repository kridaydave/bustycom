// kind = "pass"
// stdout = "cut 2 [xml]\ncut 6 [Http]\ntail 9 [Req]\ncut 6 [XMLHttp]\ntail 13 [Request]\ntail 0 [a]\n"
// exit = 0
// ---
// heck's `transform` reads its lookahead as `while let Some(&(next_i, next)) =
// char_indices.peek()`: the `Peekable`'s own `Option<&(usize, char)>`, whose two
// fields are the cached pair's. The reference is read as a place here — `pair.0`
// and `pair.1` off the borrowed tuple — because the subtype's body scanner refuses
// the `&`-destructuring pattern the crate spells; `busty-syntax`'s
// `fast_body_diff` gate is what says so. The loop slides the word by both
// indices, `&word[init..next_i]`, which is the crate's word-boundary rule: a
// lowercase character followed by an uppercase one cuts before the uppercase.
fn cuts(word: &str) {
    let mut it = word.char_indices().peekable();
    let mut init = 0;
    while let Some((i, c)) = it.next() {
        if let Some(pair) = it.peek() {
            let next_i = pair.0;
            let next = pair.1;
            if c.is_lowercase() && next.is_uppercase() {
                println!("cut {} [{}]", i, &word[init..next_i]);
                init = next_i;
            }
        } else {
            println!("tail {} [{}]", i, &word[init..]);
        }
    }
}

fn main() {
    cuts("xmlHttpReq");
    cuts("XMLHttpRequest");
    cuts("a");
}
