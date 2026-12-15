// A pattern's literals carry their own sign and their own scalar type: `-1` is one
// negated literal, `'x'` is a `char` and `b'x'` is the `u8` that byte is.
//
// The refusal this replaces said a negative literal was not a pattern at all. What
// it guards is the sign: a build that read `-1` as the subtraction of `1` from
// nothing, or that carried the digit without the sign, matches `1` instead and takes
// the wildcard arm for a value the reader named.
fn name_of(n: i32) -> &'static str {
    match n {
        -1 => "neg-one",
        0 => "zero",
        1 => "one",
        _ => "other",
    }
}

fn kind_of(c: char) -> &'static str {
    match c {
        'x' => "letter x",
        '\n' => "newline",
        _ => "something else",
    }
}

fn byte_kind(b: u8) -> &'static str {
    match b {
        b'.' => "dot",
        b'e' | b'E' => "exponent",
        _ => "digit or other",
    }
}

fn main() {
    println!("{} {} {} {}", name_of(-1), name_of(0), name_of(1), name_of(-7));
    println!("{} {} {}", kind_of('x'), kind_of('\n'), kind_of('y'));
    println!("{} {} {}", byte_kind(b'.'), byte_kind(b'E'), byte_kind(b'7'));
}
