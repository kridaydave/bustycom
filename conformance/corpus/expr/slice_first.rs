// kind = "pass"
// stdout = "Some(10)\nSome(10) Some(10)\nSome(7)\nNone\nfirst 10\nbound 10\n"
// exit = 0
// ---
// `first` on an array, on a `&[i64]` and on a `Vec` — one method, `[T]::first`,
// reached by the array's coercion and the vector's deref. It answers
// `Option<&T>`, so the value prints through the reference (`Some(10)`), a
// `match` binds the reference, and `map` hands its closure the element where it
// sits: master answered `E0599` for every one of them.
fn head(s: &[i64]) -> Option<i64> {
    s.first().map(|x| *x)
}

struct Lexer {
    tokens: Vec<u32>,
}

impl Lexer {
    fn peek(&self) -> Option<&u32> {
        self.tokens.first()
    }
}

fn main() {
    let nums = [10i64, 20, 30];
    println!("{:?}", nums.first());
    let view: &[i64] = &nums;
    println!("{:?} {:?}", view.first(), head(view));
    let owned = vec![7u32, 8];
    let lexer = Lexer { tokens: owned };
    println!("{:?}", lexer.peek());
    let empty: Vec<i64> = Vec::new();
    println!("{:?}", empty.first());
    match view.first() {
        Some(v) => println!("first {}", v),
        None => println!("none"),
    }
    if let Some(v) = view.first() {
        println!("bound {}", *v);
    }
}
