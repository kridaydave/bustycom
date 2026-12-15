// kind = "pass"
// stdout = "true true false\ntrue false true\ntrue true\ntrue true true\ntrue true\ntrue true\n"
// exit = 0
//
// A container whose *position* has no instruction of its own: `Option<(A, B)>`,
// `[&str; N]`, `[(A, B); N]` and `[Option<A>; N]`. All four were refused by name —
// the comparison of a position was an instruction (`Rvalue::Binary`) or a byte
// kernel, and a tuple or a `&str` position has neither — until the position's
// comparison became the written one, `comparison_call` again, so a nested shape
// recurses through the same funnel a source-level `<` uses.
//
// The first two lines put the deciding position first and second (and reverse it),
// then the empty option on each side of the operator, which is where a payload read
// must not happen. The last three are the position kinds: text by bytes, a tuple
// position, and an `Option` position — the last one because its own payload read
// has to stay inside the tag test at two levels.
//
// Not reachable here, and each a different wall: `[[u8; 2]; 2]` (this build's
// `ElemTy` has no array element) and `Option<[A; N]>` / `Option<Vec<A>>` (an
// `Option` of that payload is refused where it is built, before any comparison).
// ---
fn main() {
    let pair = Some((1u8, 2u8));
    let later = Some((1u8, 3u8));
    let elsewhere = Some((2u8, 0u8));
    let empty: Option<(u8, u8)> = None;
    println!("{} {} {}", pair < later, pair < elsewhere, later < pair);
    println!("{} {} {}", empty < pair, pair < empty, empty <= empty);
    println!("{} {}", pair == Some((1u8, 2u8)), pair != later);
    let words = ["ab", "cd"];
    let longer = ["ab", "ce"];
    println!("{} {} {}", words < longer, longer > words, words == ["ab", "cd"]);
    let tuples = [(1u8, 2u8), (3u8, 4u8)];
    let other = [(1u8, 2u8), (3u8, 5u8)];
    println!("{} {}", tuples < other, other >= tuples);
    let options = [Some(1u8), None];
    let later_options = [Some(2u8), None];
    println!("{} {}", options < later_options, later_options > options);
}
