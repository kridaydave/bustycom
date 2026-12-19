// kind = "pass"
// stdout = "2\n3\n"
// exit = 0
// ---
// `match self.code { .. }` through `&self`: the scrutinee is read for its tag,
// and the arms take what their own patterns name, so nothing is moved out of
// the place even when the enum owns a buffer. rustc builds this whatever the
// payload is; a build that read the field as a value refused it `E0507`
// ("cannot move out of `self.code` which is behind a reference") once the enum
// became one that owns a buffer, which serde_json's `Error::classify` over
// `ErrorCode` hits through its `Io(io::Error)` variant.
//
// The second function is the neighbour that must keep refusing: an arm that
// binds a payload by value is the move, and it is `E0507` where the binding is
// written exactly as rustc says.
enum Code {
    Text(String),
    Other,
}

struct Held {
    code: Code,
}

impl Held {
    fn classify(&self) -> u8 {
        match self.code {
            Code::Text(_) => 2,
            Code::Other => 3,
        }
    }
}

fn main() {
    let text = Held { code: Code::Text(String::from("x")) };
    println!("{}", text.classify());
    let other = Held { code: Code::Other };
    println!("{}", other.classify());
}
