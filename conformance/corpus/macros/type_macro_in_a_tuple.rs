// kind = "pass"
// stdout = "7 0\n"
// exit = 0
//
// A `macro_rules!` invoked in a **type** position *inside a tuple type*: the
// punctuation token as one element of a two-element tuple field, that tuple inside
// a generic argument, and the tuple-struct form where the invocation is a field of
// its own.
//
// This is `syn`'s `Variant` written the way `ast_struct!` writes it — its
// discriminant is an `Option` around a tuple of the punctuation token and an
// `Expr` — where the invocation sits two levels down: the tuple's element, itself
// inside a generic argument. The tuple-struct form alone always worked, because
// there the invocation *is* the field's own type and reading the type's head
// reaches it; the nested forms refused by name (see the comment inside the case).
//
// The printed line reads the discriminant through the tuple and the width of the
// tuple struct, so the expansion has to be laid out and not merely accepted.
// ---
// `struct Tuple(Token![,], Token![=])` used to refuse with:
//
//     error[BUSTY002]: a field of `Tuple` `1` is the type `Token ! [=]`, and that type is not implemented in this build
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

pub struct Variant {
    pub discriminant: Option<(Token![=], u8)>,
}

pub struct Tuple(Token![,], Token![=]);

fn main() {
    let variant = Variant { discriminant: Some((Eq, 7)) };
    let tuple = Tuple(Comma, Eq);
    let discriminant = variant.discriminant.map(|(_, value)| value).unwrap_or(0);
    println!("{} {}", discriminant, std::mem::size_of_val(&tuple));
}
