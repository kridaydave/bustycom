// kind = "pass"
// stdout = "7\n"
// exit = 0
// notes = "serde_core 1.0.230 writes its whole module tree from `crate_root!()`: the arm emits `mod private;`, and the file behind it exports `__private_serialize!`. Every item inside a module an arm wrote was walked twice — once by the expansion walk, once by the walk that spliced the expansion back — so the `#[macro_export]` there claimed the crate root's macro slot twice and was refused `E0428 the name `__private_serialize` is defined multiple times` at `src/private/doc.rs:36`, which rustc compiles. This is that shape reduced to one file: an inline module an arm writes, an exported macro inside it, and a call to it from the crate root."
//
// The macro is called from the root, which is where `#[macro_export]` puts it —
// a crate that only built would not prove the export landed where rustc puts it.
// ---
macro_rules! crate_root {
    () => {
        mod private {
            #[doc(hidden)]
            #[macro_export]
            macro_rules! __private_serialize {
                ($value:expr) => {
                    trait Serialize {
                        fn serialize(&self) -> i64 {
                            $value
                        }
                    }
                    impl Serialize for i64 {}
                };
            }
        }
    };
}

crate_root!();

fn main() {
    __private_serialize!(7);
    println!("{}", 5i64.serialize());
}
