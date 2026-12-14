// kind = "error"
// code = "E0107"
//
// A qualified generic path carries the same arity rule a bare one does: one
// parameter declared, two written, and the sentence names the type as the source
// spelled it (`shapes::Wrap`). A body that read the path but skipped the arity
// check would instantiate a template against a list it does not have.
// ---
mod shapes {
    pub struct Wrap<T>(pub T);
}

fn main() {
    let _w: shapes::Wrap<u8, u8>;
}
