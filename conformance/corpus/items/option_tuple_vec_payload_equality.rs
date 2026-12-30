// kind = "pass"
// stdout = "true false false\n"
// exit = 0
//
// `Option<(A, Vec<B>)>` equality, syn's `ItemBrace` shape (gen/eq.rs:1269):
// the tuple owns through a vector member, so the tags agree and each position is
// compared by reference; the vector position compares lengths and then each
// element through B's `PartialEq::eq`. This build refused the comparison as
// BUSTY002 ("a comparison between two options of `(Brace, Vec<Item>)`").
// ---
#[derive(PartialEq)]
struct Brace;
#[derive(PartialEq)]
struct Item { n: u8 }
fn same(a: &Option<(Brace, Vec<Item>)>, b: &Option<(Brace, Vec<Item>)>) -> bool { a == b }
fn main() {
    let x: Option<(Brace, Vec<Item>)> = Some((Brace, vec![Item { n: 1 }, Item { n: 2 }]));
    let y: Option<(Brace, Vec<Item>)> = Some((Brace, vec![Item { n: 1 }, Item { n: 2 }]));
    let z: Option<(Brace, Vec<Item>)> = Some((Brace, vec![Item { n: 1 }, Item { n: 3 }]));
    let n: Option<(Brace, Vec<Item>)> = None;
    println!("{} {} {}", same(&x, &y), same(&x, &n), same(&x, &z));
}
