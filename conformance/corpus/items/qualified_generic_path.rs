// kind = "pass"
// stdout = "3\n1\n1 2\n9\n1\n7\n"
// exit = 0
//
// A generic type named by a qualified path *in a body*: the annotation
// `shapes::Wrap<u8>`, the turbofish `size_of::<shapes::Wrap<u8>>()`, and the same
// spelling nested inside `core::option::Option<…>` and `std::vec::Vec<…>`.
//
// The item-signature parser has always read a qualified name applied to
// arguments as one name, `shapes::Wrap`, and walked it from the module the item
// is declared in. The fast body parser read the bare spelling `Wrap<T>` only and
// carried everything else as an unsupported type, so a body refused where a
// signature of the same type compiled. clap_builder writes the shape inside a
// body — `let phantom: std::marker::PhantomData<E>`, initialised by
// `Default::default()`. (Header lines that carry an equals sign are read as case
// keys, so that spelling stays below the rule.)
//
// The builtin paths are the same rule against `builtin_path_name`: a path
// spelling of `Vec`, `Box` or `Option` is the name the `use` spelling binds.
// ---
mod shapes {
    #[repr(C)]
    pub struct Wrap<T>(pub T);

    pub struct Pair<A, B>(pub A, pub B);
}

fn main() {
    let w: shapes::Wrap<u8> = shapes::Wrap(3u8);
    println!("{}", w.0);
    println!("{}", core::mem::size_of::<shapes::Wrap<u8>>());
    let p: shapes::Pair<u8, u16> = shapes::Pair(1u8, 2u16);
    println!("{} {}", p.0, p.1);
    let o: core::option::Option<shapes::Wrap<u8>> = Some(shapes::Wrap(9u8));
    match o {
        Some(v) => println!("{}", v.0),
        None => println!("none"),
    }
    let b: std::boxed::Box<u8> = Box::new(1u8);
    println!("{}", *b);
    let mut v: std::vec::Vec<u8> = Vec::new();
    v.push(7u8);
    println!("{}", v[0]);
}
