pub fn shout(word: &str) -> String {
    let mut out = String::with_capacity(word.len() + 1);
    out.push_str(word);
    out.push('!');
    out
}
