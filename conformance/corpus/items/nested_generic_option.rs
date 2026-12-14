// kind = "pass"
// stdout = "2\n8 out.txt\nfalse\n"
// exit = 0
// ---
// A type argument that is itself a type argument, on the option side: clap's
// `Option<Vec<String>>` for a flag that may repeat, and the read a program does on
// it — a `match` over a borrow that names the list, indexes it and reads an
// element's text.
//
// The sibling direction is the one this build refuses is `Vec<Option<T>>`, pinned
// by `nested_generic_vec_option.rs`; an option's payload carries an indirection and
// a vector's element is stored inline, and only the first is a shape `ElemTy` has.
fn main() {
    let raw: Vec<String> = vec![String::from("input.rs"), String::from("out.txt")];
    let want: Option<Vec<String>> = Some(raw);
    match &want {
        Some(list) => {
            println!("{}", list.len());
            println!("{} {}", list[0].len(), list[1]);
        }
        None => println!("none"),
    }
    let empty: Option<Vec<String>> = None;
    println!("{}", empty.is_some());
}
