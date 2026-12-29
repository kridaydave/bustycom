// kind = "pass"
// stdout = "true\nfalse\nfalse\n"
// exit = 0
//
// `Option<(A, B)>` equality where the tuple owns storage through one of its
// fields: syn's `ConstParam` derives `PartialEq` over
// `default: Option<(Token![=], Expr)>` (gen/eq.rs:202). The payload cannot be
// copied out of the option, so the tags are compared and then each tuple position
// through its own `PartialEq::eq` by reference. This build refused the comparison
// as BUSTY002 ("a comparison between two options of `(Eq, Expr)`").
// ---
#[derive(PartialEq, Clone)]
struct Marker;

#[derive(PartialEq, Clone)]
struct Value {
    s: String,
    n: i64,
}

fn same(a: &Option<(Marker, Value)>, b: &Option<(Marker, Value)>) -> bool {
    a == b
}

fn main() {
    let x = (Marker, Value { s: String::from("x"), n: 3 });
    let y = (Marker, Value { s: String::from("x"), n: 3 });
    let z = (Marker, Value { s: String::from("y"), n: 3 });
    println!("{}", same(&Some(x.clone()), &Some(y)));
    println!("{}", same(&Some(x.clone()), &None));
    println!("{}", same(&Some(x), &Some(z)));
}
