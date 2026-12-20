// kind = "pass"
// stdout = "[1, 2]\n[1, 2, 3, 4]\n<1>, <22>\na-b\ntrue\n0\n"
// exit = 0
//
// An inferred type argument, `collect::<Vec<_>>()`: the spelling is ordinary
// code — it is one of the most common in Rust, and `clap_builder` writes it in
// several places — and the element it leaves out is settled by the position, not
// demanded by the call.
//
// This case exists because the two front ends used to disagree about the *node*
// the `_` is: the flat body parser carries it as the name `_` (`TySrc::Named`),
// which is what `names_a_hole` reads to say a written argument demands nothing,
// and the `syn` front end carried it as `Unsupported("the type `_`")`, which
// demanded a type nothing could name. A body handed to the fallback therefore
// refused a program that runs under the flat parser and under rustc. No case
// wrote the spelling, so the parser lane could not see it; this one does.
//
// `collect::<Vec<_>>()` is written where the binding names the element, where a
// function's return type does, and as the receiver of a `join`; the struct
// turbofish `::<'_>` is the *lifetime* hole, which both front ends erase, and
// `ptr::null::<u8>()` is a type argument that is named rather than inferred and
// must keep meaning what it meant.
// ---
fn gather(n: u8) -> Vec<u8> {
    (1..=n).into_iter().collect::<Vec<_>>()
}

struct Token<'a>(&'a str);

fn main() {
    let v: Vec<u8> = vec![1u8, 2u8].into_iter().collect::<Vec<_>>();
    println!("{:?}", v);
    println!("{:?}", gather(4));
    let dotted = vec![1u32, 22u32].into_iter().map(|n| format!("<{n}>")).collect::<Vec<_>>();
    println!("{}", dotted.join(", "));
    let names = vec!["a", "b"].into_iter().map(|s| s.to_string()).collect::<Vec<_>>();
    println!("{}", names.join("-"));
    let token = Token::<'_>("kept");
    println!("{}", std::ptr::null::<u8>().is_null() && !token.0.is_empty());
    let empty: Vec<u8> = Vec::new();
    println!("{}", empty.len());
}
