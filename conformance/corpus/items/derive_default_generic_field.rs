// kind = "pass"
// stdout = "0\n0\n1\n7\n"
// exit = 0
//
// A field whose type is applied to arguments has a default exactly when that
// type answers `Default`, which is clap_builder's `Extensions`: its one field is
// `FlatMap<AnyValueId, AnyValue>`, and `util/flat_map.rs` carries
// `impl<K: PartialEq + Eq, V> Default for FlatMap<K, V>`. rustc's expansion
// writes `Default::default()` and infers the arguments from the field; this
// build names the written type and lets the field's declared type supply them,
// so the same impl is reached by the same bounds — a `Key` outside them is
// rustc's `E0277`, and a type with no impl is its `E0599`.
//
// The empty map is printed first, then filled: a default that answered an
// uninitialised or shared buffer would show in either number. The qualified
// spelling is the same field addressed by path (`crate::FlatMap`), and the
// `Box` is the constructor whose pointee the derive writes by name.
// ---
struct FlatMap<K, V> {
    keys: Vec<K>,
    values: Vec<V>,
}

impl<K: PartialEq + Eq, V> Default for FlatMap<K, V> {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            values: Vec::new(),
        }
    }
}

impl<K: PartialEq + Eq, V> FlatMap<K, V> {
    fn insert(&mut self, key: K, value: V) {
        self.keys.push(key);
        self.values.push(value);
    }

    fn len(&self) -> usize {
        self.keys.len()
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Key(u64);

#[derive(Clone)]
struct Value(u8);

#[derive(Default)]
struct Extensions {
    extensions: FlatMap<Key, Value>,
    copied: crate::FlatMap<Key, Value>,
    boxed: Box<Counter>,
}

#[derive(Default)]
struct Counter {
    hits: u8,
}

fn main() {
    let mut e = Extensions::default();
    println!("{}", e.extensions.len());
    println!("{}", e.copied.len() + e.boxed.hits as usize);
    e.extensions.insert(Key(1), Value(7));
    println!("{}", e.extensions.len());
    println!("{}", e.extensions.values[0].0);
}
