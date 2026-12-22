// A parameterised alias names its expansion wherever a type is read: a
// parameter's type, a return type, the expected type of a constructor, and the
// qualifier of an associated function with the list written on the alias. This is
// serde_json's `tri!` scrutinee (`crate::error::Result<T>`) reduced.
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
    let written = Res::<u8>::Ok(9u8);
    match written {
        Ok(v) => println!("{}", v),
        Err(_) => println!("err"),
    }
    let failed = Res::Err(MyErr);
    let wide: Res<u16> = widen(failed);
    match wide {
        Ok(_) => println!("{}", 0),
        Err(_) => println!("err"),
    }
}
