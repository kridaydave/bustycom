// kind = "pass"
// stdout = "2 0 0 0\n0 2\n[ab##] [##ab]\n[b] [b]\n[aaa] [baa]\n[9] [9]\n[ab] [ab]\n[x--] [--x]\n[7 ] [8. ]\n"
// exit = 0
//
// `str::trim_start_matches` and `trim_end_matches`, the pair proc-macro2 reads a raw
// identifier with (`src/lib.rs:1467-1470`: `len - trim_start_matches('#').len()`,
// then the same signs off the far end). The pattern is the same `P: Pattern`
// position `starts_with` takes, so a `char` **variable** arrives as the text it
// spells, a `&str` pattern strips whole repeats of a run, and the empty pattern
// strips nothing — rustc's answer rather than a walk that never advances. The
// multi-byte scalars are three and four bytes wide, so a pattern that stripped one
// byte would cut a scalar in half and print text no reader can decode.
// ---
struct Repr<'a> {
    text: &'a str,
}

impl<'a> Repr<'a> {
    fn pounds(&self, signs: char) -> usize {
        self.text.len() - self.text.trim_start_matches(signs).len()
    }
    fn trailing(&self, signs: char) -> usize {
        self.text.len() - self.text.trim_end_matches(signs).len()
    }
}

fn main() {
    let raw = Repr { text: "##fn" };
    let plain = Repr { text: "fn" };
    let hash = '#';
    println!("{} {} {} {}", raw.pounds(hash), raw.trailing(hash), plain.pounds(hash), plain.trailing(hash));
    let tail = Repr { text: "ab##" };
    println!("{} {}", tail.pounds(hash), tail.trailing(hash));
    println!("[{}] [{}]", "##ab##".trim_start_matches('#'), "##ab##".trim_end_matches('#'));
    println!("[{}] [{}]", "aaab".trim_start_matches("a"), "baaa".trim_end_matches("a"));
    println!("[{}] [{}]", "aaa".trim_start_matches(""), "baa".trim_end_matches(""));
    println!("[{}] [{}]", "€€9".trim_start_matches('€'), "9€€".trim_end_matches('€'));
    println!("[{}] [{}]", "😀😀ab".trim_start_matches('😀'), "ab😀😀".trim_end_matches('😀'));
    let owned = String::from("--x--");
    let dash = '-';
    println!("[{}] [{}]", owned.trim_start_matches(dash), owned.trim_end_matches(dash));
    println!("[{}] [{}]", ownless(" 7 "), dotless("8. "));
}

fn ownless(text: &'static str) -> &'static str {
    text.trim_start_matches(' ')
}

fn dotless(text: &'static str) -> &'static str {
    text.trim_end_matches('.')
}
