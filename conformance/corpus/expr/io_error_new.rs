// kind = "pass"
// stdout = "boom\neof\nplain\ninvalid input parameter\nowned\ntrue\ntrue\ntrue\n"
// exit = 0
// ---
// `io::Error`'s constructors, which the std surface did not declare at all: it
// carried `write_zero`, `kind` and `raw_os_error` and nothing that makes an
// error from a payload, so `io::Error::new(ErrorKind::InvalidData, j)` — the
// shape serde_json's `impl From<Error> for io::Error` writes — was `E0599`.
//
// rustc's two renderings are what the first five lines pin: an error a payload
// made prints the payload and nothing else (`boom`, `owned`), and one the kind
// alone names prints the kind's own sentence (`invalid input parameter`). The
// kinds below are the tail of rustc's list this build carries; a variant's
// index is the code an `Error` carries, so `UnexpectedEof` sits last rather than
// where rustc puts it.
use std::io;

fn main() {
    let payload = io::Error::new(io::ErrorKind::InvalidData, "boom");
    println!("{}", payload);
    let eof = io::Error::new(io::ErrorKind::UnexpectedEof, "eof");
    println!("{}", eof);
    let other = io::Error::other("plain");
    println!("{}", other);
    let kinded = io::Error::from(io::ErrorKind::InvalidInput);
    println!("{}", kinded);
    let owned = io::Error::new(io::ErrorKind::Other, String::from("owned"));
    println!("{}", owned);
    println!("{}", payload.kind() == io::ErrorKind::InvalidData);
    println!("{}", eof.kind() == io::ErrorKind::UnexpectedEof);
    println!("{}", eof.raw_os_error().is_none());
}
