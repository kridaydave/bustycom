// The empty array literal in every position that can name its element: a `let`
// annotation, a `&[T]` and a `&mut [T]` binding, a `[T; 0]` and a `&[T]` parameter,
// a struct field's declared type, a turbofish's substitution, a return type and a
// `const` item — plus an element that owns heap memory, which owns nothing at length
// zero. rustc infers the element from the position; this compiler refused all of
// them by name until the literal learned to read it.
struct Empty {
    items: [i32; 0],
}

struct Outer {
    inner: Empty,
}

const EMPTY: [u8; 0] = [];

fn len_of_array(a: [i32; 0]) -> usize {
    a.len()
}

fn len_of_slice(s: &[i32]) -> usize {
    s.len()
}

fn len_of_pairs(pairs: &[(String, u8)]) -> usize {
    pairs.len()
}

fn identity<T>(x: T) -> T {
    x
}

fn none() -> [i32; 0] {
    []
}

fn make() -> Outer {
    Outer { inner: Empty { items: [] } }
}

fn main() {
    let annotated: [i32; 0] = [];
    println!("annotated {}", annotated.len());

    let borrowed: &[u8] = &[];
    println!("borrowed {}", borrowed.len());

    let mutable: &mut [u8] = &mut [];
    println!("mutable {}", mutable.len());

    println!("param array {}", len_of_array([]));
    println!("param slice {}", len_of_slice(&[]));
    println!("param owning slice {}", len_of_pairs(&[]));

    let holder = Empty { items: [] };
    println!("field {}", holder.items.len());
    let outer = make();
    println!("nested field {}", outer.inner.items.len());

    let turbofished = identity::<[i32; 0]>([]);
    println!("turbofish {}", turbofished.len());
    let turbofished_slice = identity::<&[u8]>(&[]);
    println!("turbofish slice {}", turbofished_slice.len());

    println!("return {}", none().len());
    println!("const {}", EMPTY.len());

    let owning: &[String] = &[];
    println!("owning {}", owning.len());

    let joined: [u8; 0] = if owning.len() == 0 { [] } else { [] };
    println!("join {}", joined.len());
}
