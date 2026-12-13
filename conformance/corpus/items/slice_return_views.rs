// kind = "pass"
// stdout = "[104, 105, 33]\n[1, 2, 3, 4]\n[2, 3, 4]\n0\n3\n[7, 8, 9]\n3 9\n104 105 33 \n"
// exit = 0
//
// A function that declares and returns `&[u8]`: a view of a field, a view of a slice
// of a field, a view of an argument, a zero-length view, and each result used where a
// caller uses one — `Debug`, `.len()`, indexing, `.iter()` and a binding held across
// statements. The value is the pair a `&str` already is, so a slice return is the one
// construct `os::OsStrExt::as_bytes` and `borrow::Borrow` both need.
//
// Every view here comes from somewhere the caller owns: `&self` for the three methods
// and a `&[u8]` parameter for the free function, which is the source the registration
// accepts and the body's tail proves. The shapes that do not are mistakes, not
// features: a body that borrows its own local is refused by name
// (`slice_view_of_local.rs`, `slice_view_of_temporary.rs` in the compiler's refusals),
// and so is a view taken of a temporary receiver.
// ---
struct Blob {
    head: [u8; 3],
    tail: Chunk,
}

struct Chunk {
    body: [u8; 4],
}

impl Blob {
    fn as_bytes(&self) -> &[u8] {
        &self.head
    }

    fn chunk(&self) -> &[u8] {
        &self.tail.body
    }

    fn rest(&self) -> &[u8] {
        &self.tail.body[1..]
    }

    fn nothing(&self) -> &[u8] {
        &self.tail.body[2..2]
    }
}

fn first(bytes: &[u8]) -> &[u8] {
    bytes
}

fn main() {
    let blob = Blob { head: [104, 105, 33], tail: Chunk { body: [1, 2, 3, 4] } };
    println!("{:?}", blob.as_bytes());
    println!("{:?}", blob.chunk());
    println!("{:?}", blob.rest());
    println!("{}", blob.nothing().len());
    println!("{}", blob.as_bytes().len());
    let plain = [7u8, 8u8, 9u8];
    println!("{:?}", first(&plain));
    let view = first(&plain);
    println!("{} {}", view.len(), view[2]);
    for byte in blob.as_bytes().iter() {
        print!("{} ", byte);
    }
    println!("");
}
