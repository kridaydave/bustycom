// kind = "pass"
// stdout = "true false false false\n"
// exit = 0
//
// `Option<String>` equality, syn's `File::shebang` / `frontmatter` shape
// (gen/eq.rs:866): the payload owns a text buffer, so the tags are compared and,
// when set, the two strings by their borrowed byte views. This build refused the
// comparison as BUSTY002 ("a comparison between two options of `String`").
// ---
fn same(a: &Option<String>, b: &Option<String>) -> bool { a == b }
fn main() {
    let x: Option<String> = Some(String::from("abc"));
    let y: Option<String> = Some(String::from("abc"));
    let z: Option<String> = Some(String::from("abd"));
    let n: Option<String> = None;
    println!("{} {} {} {}", same(&x, &y), same(&x, &n), same(&x, &z), !same(&x, &x));
}
