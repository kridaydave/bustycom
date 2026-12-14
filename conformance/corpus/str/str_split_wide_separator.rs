// kind = "pass"
// stdout = "comma 0 [a] 1\ncomma 1 [b] 1\ncomma 2 [] 0\ncomma 3 [c] 1\naccent 0 [a] 1\naccent 1 [b] 1\neuro 0 [] 0\neuro 1 [x] 1\neuro 2 [] 0\neuro 3 [y] 1\nemoji 0 [a] 1\nemoji 1 [b] 1\nemoji 2 [] 0\nmissing 0 [abc] 3\nrepeated 0 [] 0\nrepeated 1 [] 0\nrepeated 2 [] 0\nrepeated 3 [] 0\nempty 0 [] 0\nwhole 0 [] 0\nwhole 1 [] 0\nleading 0 [] 0\nleading 1 [abc] 3\nwide_text 0 [h\u00e9llo] 6\nwide_text 1 [w\u00f6rld] 6\nwide_text 2 [] 0\n"
// exit = 0
// ---
fn parts(label: &str, text: &str, sep: char) {
    let mut split = text.split(sep);
    let mut turn = 0;
    while let Some(part) = split.next() {
        println!("{} {} [{}] {}", label, turn, part, part.len());
        turn += 1;
    }
}

fn main() {
    parts("comma", "a,b,,c", ',');
    parts("accent", "aéb", 'é');
    parts("euro", "€x€€y", '€');
    parts("emoji", "a😀b😀", '😀');
    parts("missing", "abc", 'z');
    parts("repeated", "ééé", 'é');
    parts("empty", "", ',');
    parts("whole", "é", 'é');
    parts("leading", "€abc", '€');
    parts("wide_text", "héllo,wörld,", ',');
}
