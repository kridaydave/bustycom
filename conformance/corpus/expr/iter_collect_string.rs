// kind = "pass"
// stdout = "h\u00e9llo\t\"w\u00f6rld|h\u00e9llo\t\"w\u00f6rld|14\ndlr\u00f6w\"\toll\u00e9h|12\nh\u00e9llo\\t\\\"w\u00f6rld|h\u00e9llo\\t\\\"w\u00f6rld\nabc|abc|abc|\"abc\"\n"
// exit = 0
//
// `collect::<String>()` over a `char` iterator is the one collection whose item is
// a scalar rather than a copy of a slot: `impl FromIterator<char> for String`, and
// beside it `impl FromIterator<&char> for String`, which the `Vec<char>::iter()`
// row below reaches.
//
// Both spellings of the demand are pinned: the turbofish (`collect::<String>()`)
// and the position (`let s: String = ….collect()`), because before this unit the
// turbofish was dropped entirely — the chain answered a `Vec<char>` under a
// `String` annotation, and a program that only took the length of the answer ran
// and printed the right number with the wrong type. The `{:?}` row is what the
// wrong type printed: `['a', 'b', 'c']` where rustc prints `"abc"`.
//
// `escape_debug` and `bytes().map(|b| char::from(b))` are the other two heads a
// later crate collects: `anyhow` builds a message out of the first, and a byte
// reader the second. `char::from` is `impl From<u8> for char`, the one width core
// gives it.
// ---
fn main() {
    let text = "h\u{e9}llo\t\"w\u{f6}rld";
    let a: String = text.chars().collect();
    let b = text.chars().collect::<String>();
    let d: String = text.chars().rev().collect();
    let e = text.escape_debug().collect::<String>();
    let f: String = text.escape_debug().collect();
    let ascii = "abc";
    let c: String = ascii.bytes().map(|x| char::from(x)).collect();
    let chars = vec!['a', 'b', 'c'];
    let g: String = chars.iter().collect();
    let h: String = chars.clone().into_iter().collect();
    println!("{}|{}|{}", a, b, a.len());
    println!("{}|{}", d, d.chars().count());
    println!("{}|{}", e, f);
    println!("{}|{}|{}|{:?}", c, g, h, g);
}
