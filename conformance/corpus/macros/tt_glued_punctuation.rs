// kind = "pass"
// stdout = "colon2 colon1 += lt2 [::]\n"
// exit = 0
//
// A `tt` fragment matches one token tree, and a glued punctuation token such as
// `::` or `+=` is one tree: `quote!`'s `quote_token!` receives its `$curr:tt`
// that way, and a matcher that split the run into two `:` tokens took the
// single-colon arm and built `: : Serialize`, which `syn::parse_quote!` then
// refused with "unexpected token".
// ---
macro_rules! class {
    (:: $x:ident) => {
        "colon2"
    };
    (: $x:ident) => {
        "colon1"
    };
}

macro_rules! show {
    ($t:tt) => {
        stringify!($t)
    };
}

macro_rules! forward {
    ($t:tt $x:ident) => {
        class!($t $x)
    };
}

macro_rules! literal {
    (:: $tokens:ident) => {
        "lt2"
    };
    (: $tokens:ident) => {
        "lt1"
    };
}

fn main() {
    let joined = 1;
    println!(
        "{} {} {} {} [{}]",
        forward!(:: a),
        class!(: a),
        show!(+=),
        literal!(:: joined),
        show!(::),
    );
}
