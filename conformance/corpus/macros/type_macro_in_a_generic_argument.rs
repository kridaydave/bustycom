// kind = "pass"
// stdout = "2 true 2\n"
// exit = 0
//
// A `macro_rules!` invoked in a **type** position *inside a generic argument*: the
// punctuation token as the argument of an `Option`, of a `Vec`, and of a `Vec` in a
// function parameter.
//
// `type_macro_field.rs` pins the invocation written as a field's own type, which
// reading the type's head reaches. Written one level down — as the argument of an
// applied type, which is how `syn` writes its punctuated field on every struct its
// `ast_struct!` declares — the head is the `Option`/`Vec` and the invocation was
// never reached, so the field refused by name (see the comment inside the case).
//
// The walk now descends the written type, so the argument is expanded where it
// sits. The printed line reads the field and the length of the parameter list, so
// a build that expands the type but lays out the wrong width fails the bytes.
// ---
// `struct Fields { named: Option<Token![,]> }` used to refuse with:
//
//     error[BUSTY002]: a field of `Fields` `named` is the type `Token ! [,]`, and that type is not implemented in this build
macro_rules! Token {
    [,] => {
        Comma
    };
    [=] => {
        Eq
    };
}

pub struct Comma;
pub struct Eq;

pub struct Fields {
    pub named: Option<Token![,]>,
    pub pairs: Vec<Token![=]>,
}

fn counted(items: Vec<Token![,]>) -> usize {
    items.len()
}

fn main() {
    let fields = Fields { named: Some(Comma), pairs: vec![Eq, Eq] };
    println!("{} {} {}", fields.pairs.len(), fields.named.is_some(), counted(vec![Comma, Comma]));
}
