// kind = "pass"
// stdout = "probe/item.rs\nprobe/item\nfoo.rs\nfoo.tar\n/a/b/c.rs\n/a/b/c\n/a/b.rs\n.\n"
// exit = 0
// notes = "`Path::with_extension` on a path with no extension, an empty one, an absolute one and a path whose last component is a dot."
// ---
//
// `with_extension` replaces what follows the last dot of the last component, and
// drops the dot with an empty extension. A last component that is not a file name
// (`/`, `..`, `.`) has no extension to replace and is answered as written.
use std::path::Path;

fn main() {
    println!("{}", Path::new("probe/item").with_extension("rs").display());
    println!("{}", Path::new("probe/item.rs").with_extension("").display());
    println!("{}", Path::new("foo").with_extension("rs").display());
    println!("{}", Path::new("foo.tar.gz").with_extension("").display());
    println!("{}", Path::new("/a/b/c").with_extension("rs").display());
    println!("{}", Path::new("/a/b/c.d").with_extension("").display());
    println!("{}", Path::new("/a/b/").with_extension("rs").display());
    println!("{}", Path::new(".").with_extension("rs").display());
}
