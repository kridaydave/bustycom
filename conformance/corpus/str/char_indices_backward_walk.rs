// kind = "pass"
// stdout = "Some((1, 'é'))\nSome((0, 'a'))\nNone\nSome((1, 'é'))\nSome((5, 'o'))\n"
// exit = 0
//
// `CharIndices` walked from the back: the index it reports is the scalar's byte
// offset, the same number a walk from the front gives for it. `"aé"` is three
// bytes, so the scalar ending at the end of the text begins at byte 1 and the
// lead-back over its continuation byte is what finds that out — a counter that
// stepped once per scalar would say 1 for the wrong reason and would report 2 for
// `"éa"`'s second scalar.
//
// `last` and `nth` are the front consumers over the same type, so a case that
// broke only the backward direction would still fail on its first line while a
// case that broke only the front one would fail on the fourth.
// ---
fn main() {
    let mut ci = "aé".char_indices();
    println!("{:?}", ci.next_back());
    println!("{:?}", ci.next());
    println!("{:?}", ci.next_back());
    println!("{:?}", "héllo".char_indices().nth(1));
    println!("{:?}", "héllo".char_indices().last());
}
