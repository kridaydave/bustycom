// kind = "pass"
// stdout = "3\nerr\n"
// exit = 0
// ---
// A parameterised alias is a type constructor, and every position that reads a
// type reads its expansion: the parameter's type `Res<u8>`, the return type
// `Res<u16>` and the expected type of a constructor `Res::Ok(3u8)`. This is
// serde_json's `tri!` shape reduced — `crate::error::Result<T>` is
// `pub type Result<T> = result::Result<T, Error>`, and every one of the macro's
// 284 expansions whose scrutinee it types hit `E0308 mismatched types: expected
// `Result`, found `Result``, which is a sentence true of no program.
struct MyErr;

type Res<T> = Result<T, MyErr>;

fn widen(r: Res<u8>) -> Res<u16> {
    match r {
        Ok(v) => Ok(v as u16),
        Err(e) => Err(e),
    }
}

fn main() {
    let r: Res<u8> = Res::Ok(3u8);
    match widen(r) {
        Ok(v) => println!("{}", v),
        Err(_) => println!("err"),
    }
    let bad: Res<u16> = widen(Res::Err(MyErr));
    match bad {
        Ok(_) => println!("{}", 0),
        Err(_) => println!("err"),
    }
}
