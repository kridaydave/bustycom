//! The `core` floor this build ships, as Rust the front end reads.
//!
//! `core::fmt`, `core::mem`, `core::str`, `core::cmp`, `core::iter` and the rest are
//! spliced into every crate root as `pub mod core` before lowering, so a crate that
//! spells `core::str::from_utf8` reaches an ordinary item and not a name the compiler
//! recognises at a call site. The leaves that touch the machine are `loop {}` markers
//! registered as intrinsics; everything else is ordinary Rust that the machinery the
//! corpus already pins for a user's own types then instantiates, lays out and calls.
//!
//! It lives here rather than beside the `std` splice in `prelude.rs` because the two
//! halves of the floor move for different reasons: `std` follows the host surface, and
//! `core` follows the language surface the target crates reach for. The operator and
//! iterator families (`core::ops`, the `core::iter` protocol) are the next additions and
//! belong to this file.

pub const SOURCE: &str = r#"
pub mod core {
    /// `core::mem`: the leaves that read, write and forget a value's bytes.
    ///
    /// Three of these are source and two are not. `size_of` and
    /// `size_of_val` answer a question only the instantiation knows — the size of
    /// the `T` it was built with — and `swap`, `replace` and `take` move bytes
    /// with no Rust expression for the move, so those are `loop {}` markers whose
    /// names the backend matches, like every other intrinsic in the prelude.
    /// `forget` is a marker too, and the marker is an empty emission on purpose:
    /// the value left its scope by being passed here.
    pub mod mem {
        pub fn size_of<T>() -> usize {
            __busty_size_of::<T>()
        }

        pub fn size_of_val<T>(value: &T) -> usize {
            __busty_size_of_val(value)
        }

        pub fn align_of<T>() -> usize {
            __busty_align_of::<T>()
        }

        pub fn swap<T>(a: &mut T, b: &mut T) {
            __busty_swap(a, b)
        }

        pub fn replace<T>(dest: &mut T, src: T) -> T {
            __busty_replace(dest, src)
        }

        pub fn take<T>(dest: &mut T) -> T {
            __busty_take(dest)
        }

        pub fn forget<T>(value: T) {
            __busty_forget(value)
        }

        /// `mem::drop` runs the destructor a scope's end would have run. The value
        /// moves into `__busty_release`, which is where this build emits it: an
        /// empty body would drop it as a live local of *this* frame, one call too
        /// late for the caller to have given it up.
        pub fn drop<T>(value: T) {
            __busty_release(value)
        }

        /// A slot a value is written into after the slot itself exists, which is
        /// what a buffer is: `MaybeUninit<[u8; 24]>::uninit()` is 24 bytes the
        /// program owns and has not written yet.
        ///
        /// The field is a plain `T` because this build has no union and no
        /// `ManuallyDrop`: `uninit()` writes zeros and `assume_init` moves the
        /// field out. Nothing here suppresses a drop that rustc would too — this
        /// build's drop glue runs for a `Box`, a `Vec` and a `String`, and a
        /// `MaybeUninit<Box<T>>` that is dropped drops its payload where rustc's
        /// does not. `compiler/corpus/README.md` names that divergence; no case
        /// depends on it.
        pub struct MaybeUninit<T> {
            value: T,
        }

        // `core::mem::MaybeUninit` is `Copy` exactly when its payload is, which is
        // the bound rustc's own impl carries: itoa's `Buffer` holds
        // `[MaybeUninit<u8>; 40]` as a field and implements `Copy`, and without this
        // the field is not copyable and the impl is `E0204`.
        impl<T: Copy> Copy for MaybeUninit<T> {}

        impl<T: Copy> Clone for MaybeUninit<T> {
            fn clone(&self) -> MaybeUninit<T> {
                MaybeUninit { value: self.value }
            }
        }

        impl<T> MaybeUninit<T> {
            pub fn uninit() -> Self {
                __busty_uninit()
            }

            pub fn write(&mut self, value: T) {
                self.value = value;
            }

            pub fn assume_init(self) -> T {
                self.value
            }
        }

        fn __busty_size_of<T>() -> usize {
            loop {}
        }

        fn __busty_size_of_val<T>(value: &T) -> usize {
            loop {}
        }

        fn __busty_align_of<T>() -> usize {
            loop {}
        }

        fn __busty_swap<T>(a: &mut T, b: &mut T) {
            loop {}
        }

        fn __busty_replace<T>(dest: &mut T, src: T) -> T {
            loop {}
        }

        fn __busty_take<T>(dest: &mut T) -> T {
            loop {}
        }

        fn __busty_forget<T>(value: T) {
            loop {}
        }

        fn __busty_release<T>(value: T) {
            loop {}
        }

        fn __busty_uninit<T>() -> T {
            loop {}
        }
    }

    pub mod fmt {
        // `fmt::Result`: `Ok(())` or `Err(Error)`. A nominal type of its own, not
        // the generic `Result`, so a `std::io::Result` — a differently-declared
        // type with a different `DefId` — can never satisfy it and the reverse
        // holds. They share a shape and not an identity.
        pub enum Result {
            Ok(()),
            Err(Error),
        }

        pub struct Error {
            pub code: i64,
        }

        pub struct Formatter {
            pub handle: i64,
        }

        /// The formatter's own heap buffer, as `Formatter::take` hands it back: a
        /// handle rustc has no type for. It is named `Buffer` rather than `String`
        /// so that `String` inside `core::fmt` is the language's own type, which is
        /// what `Arguments` holds.
        pub struct Buffer {
            pub handle: i64,
        }

        /// `core::fmt::Arguments`: what `format_args!` produced, already formatted.
        ///
        /// rustc's `Arguments` borrows the pieces of the call that built it and
        /// cannot outlive it. This one owns its text, so a program that returns an
        /// `Arguments` from a function compiles here where rustc's borrow checker
        /// refuses it: the divergence is named in `compiler/corpus/README.md`.
        pub struct Arguments<'a> {
            pub text: String,
        }

        impl<'a> Clone for Arguments<'a> {
            fn clone(&self) -> Arguments<'a> {
                Arguments { text: String::from(self.text.as_str()) }
            }
        }

        impl<'a> Arguments<'a> {
            pub fn new(text: String) -> Arguments<'a> {
                Arguments { text }
            }
        }

        impl<'a> Display for Arguments<'a> {
            fn fmt(&self, f: &mut Formatter) -> Result {
                f.write_str(self.text.as_bytes());
                Result::Ok(())
            }
        }

        pub trait Display {
            fn fmt(&self, f: &mut Formatter) -> Result;
        }

        /// `impl Display for char`: one scalar, encoded as UTF-8 by the
        /// formatter's own leaf.
        impl Display for char {
            fn fmt(&self, f: &mut Formatter) -> Result {
                f.write_char(*self)
            }
        }

        /// The one-scalar case mappings `char::to_lowercase` and
        /// `char::to_uppercase` answer with here: rustc's iterators also
        /// carry the multi-scalar expansions (`ß` uppercases to `SS`, `İ`
        /// lowercases to two scalars), which a single `char` answer cannot
        /// spell, so those scalars come back unchanged. The ranges below are
        /// the contiguous blocks where the mapping is one offset — ASCII,
        /// Latin-1 supplement, Greek and Cyrillic — plus the few singled-out
        /// scalars whose pair is one scalar (`ı` to `I`, `ſ` to `S`).
        pub fn lower_char(c: char) -> char {
            let n = c as u32;
            if n >= 65 && n <= 90 {
                return char::from_u32(n + 32).unwrap();
            }
            if n >= 0xC0 && n <= 0xDE && n != 0xD7 {
                return char::from_u32(n + 32).unwrap();
            }
            if n >= 0x391 && n <= 0x3A1 {
                return char::from_u32(n + 32).unwrap();
            }
            if n >= 0x3A3 && n <= 0x3A9 {
                return char::from_u32(n + 32).unwrap();
            }
            if n >= 0x410 && n <= 0x42F {
                return char::from_u32(n + 32).unwrap();
            }
            if n >= 0x400 && n <= 0x40F {
                return char::from_u32(n + 80).unwrap();
            }
            c
        }

        pub fn upper_char(c: char) -> char {
            let n = c as u32;
            if n >= 97 && n <= 122 {
                return char::from_u32(n - 32).unwrap();
            }
            if n >= 0xE0 && n <= 0xFE && n != 0xF7 {
                return char::from_u32(n - 32).unwrap();
            }
            if n >= 0x3B1 && n <= 0x3C1 {
                return char::from_u32(n - 32).unwrap();
            }
            if n >= 0x3C3 && n <= 0x3CB {
                return char::from_u32(n - 32).unwrap();
            }
            if n == 0x3C2 {
                return 'Σ';
            }
            if n >= 0x430 && n <= 0x44F {
                return char::from_u32(n - 32).unwrap();
            }
            if n >= 0x450 && n <= 0x45F {
                return char::from_u32(n - 80).unwrap();
            }
            if n == 0x131 {
                return 'I';
            }
            if n == 0x17F {
                return 'S';
            }
            c
        }

        pub trait Debug {
            fn fmt(&self, f: &mut Formatter) -> Result;
        }

        /// `core::fmt::Alignment`: where a padded value sits in its field.
        ///
        /// Three unit variants, in rustc's order (`Left`, `Right`, `Center`), so a
        /// `match` over one is a `match` over an ordinary enum. The real enum is
        /// `#[non_exhaustive]`; nothing compiled here can see that marker, and the
        /// corpus writes the `_` arm rustc requires from outside the crate.
        pub enum Alignment {
            Left,
            Right,
            Center,
        }

        /// `core::fmt::Write`: the sink a `Display` impl writes through.
        ///
        /// rustc's trait also has a provided `write_fmt`; this build's `write!`
        /// lowers straight to `Formatter`'s own leaves rather than through this
        /// trait, so only the two required methods are declared here. A crate that
        /// implements `Write` for its own type gets method dispatch on that type;
        /// `write!(my_writer, …)` is still the `&mut Formatter` form the macro
        /// checks, and `compiler/corpus/README.md` names that divergence.
        pub trait Write {
            fn write_str(&mut self, s: &str) -> Result;

            fn write_char(&mut self, c: char) -> Result;
        }

        impl Formatter {
            pub fn open(kind: i64) -> Formatter {
                loop {}
            }
            pub fn append(&mut self, s: &[u8]) {
                loop {}
            }
            pub fn flush(&mut self) {
                loop {}
            }
            pub fn write_str(&mut self, s: &[u8]) {
                loop {}
            }
            pub fn write_int(&mut self, v: i64) {
                loop {}
            }
            pub fn write_uint(&mut self, v: u64) {
                loop {}
            }
            pub fn write_bool(&mut self, v: bool) {
                loop {}
            }
            pub fn write_str_debug(&mut self, s: &[u8]) {
                loop {}
            }
            pub fn write_float(&mut self, v: f64) {
                loop {}
            }
            pub fn write_float_debug(&mut self, v: f64) {
                loop {}
            }
            pub fn take(&mut self) -> Buffer {
                loop {}
            }

            /// The minimum field width the format string asked for. Every format
            /// spec this build's `write!`/`format!` accepts is bare, so no sink
            /// carries one: `None` is what rustc answers for the same program.
            pub fn width(&self) -> Option<usize> {
                None
            }

            /// The alignment a width would use, or `None` when none was written.
            pub fn align(&self) -> Option<Alignment> {
                None
            }

            /// The fill character a width would pad with: rustc's default is a
            /// space.
            pub fn fill(&self) -> char {
                ' '
            }

            /// Append one Unicode scalar, encoded as UTF-8.
            pub fn write_char(&mut self, c: char) -> Result {
                let mut code: u32 = c as u32;
                let mut buf: [u8; 4] = [0; 4];
                let mut len: usize = 1;
                if code < 128 {
                    buf[0] = code as u8;
                } else if code < 2048 {
                    buf[0] = (192 | (code >> 6)) as u8;
                    buf[1] = (128 | (code & 63)) as u8;
                    len = 2;
                } else if code < 65536 {
                    buf[0] = (224 | (code >> 12)) as u8;
                    buf[1] = (128 | ((code >> 6) & 63)) as u8;
                    buf[2] = (128 | (code & 63)) as u8;
                    len = 3;
                } else {
                    buf[0] = (240 | (code >> 18)) as u8;
                    buf[1] = (128 | ((code >> 12) & 63)) as u8;
                    buf[2] = (128 | ((code >> 6) & 63)) as u8;
                    buf[3] = (128 | (code & 63)) as u8;
                    len = 4;
                }
                self.append(&buf[0..len]);
                Result::Ok(())
            }
        }
    }

    /// `core::str`: the from-string trait every parser implements.
    ///
    /// rustc's `FromStr` names its error as an associated type (`type Err`), and so
    /// does this one: the integer and `String` impls bind it to the nominal
    /// `ParseError` below. A parser in a crate answers it with its own error type,
    /// which is how `semver`'s `Version` implements it.
    pub mod str {
        pub struct ParseError {
            pub code: i64,
        }

        /// The unchecked sibling of `std::str::from_utf8`: the caller has
        /// vouched for the text, so the bytes are handed back as `&str`
        /// with no validation.
        pub unsafe fn from_utf8_unchecked(bytes: &[u8]) -> &str {
            loop {}
        }

        pub trait FromStr {
            type Err;
            fn from_str(s: &str) -> Result<Self, Self::Err>;
        }

        impl FromStr for String {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<String, ParseError> {
                Result::Ok(String::from(s))
            }
        }

        impl FromStr for u8 {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<u8, ParseError> {
                let parsed: Result<u8, crate::std::str::ParseIntError> = s.parse();
                match parsed {
                    Result::Ok(value) => Result::Ok(value),
                    Result::Err(_) => Result::Err(ParseError { code: 1 }),
                }
            }
        }

        impl FromStr for u16 {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<u16, ParseError> {
                let parsed: Result<u16, crate::std::str::ParseIntError> = s.parse();
                match parsed {
                    Result::Ok(value) => Result::Ok(value),
                    Result::Err(_) => Result::Err(ParseError { code: 1 }),
                }
            }
        }

        impl FromStr for u32 {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<u32, ParseError> {
                let parsed: Result<u32, crate::std::str::ParseIntError> = s.parse();
                match parsed {
                    Result::Ok(value) => Result::Ok(value),
                    Result::Err(_) => Result::Err(ParseError { code: 1 }),
                }
            }
        }

        impl FromStr for u64 {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<u64, ParseError> {
                let parsed: Result<u64, crate::std::str::ParseIntError> = s.parse();
                match parsed {
                    Result::Ok(value) => Result::Ok(value),
                    Result::Err(_) => Result::Err(ParseError { code: 1 }),
                }
            }
        }

        impl FromStr for usize {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<usize, ParseError> {
                let parsed: Result<usize, crate::std::str::ParseIntError> = s.parse();
                match parsed {
                    Result::Ok(value) => Result::Ok(value),
                    Result::Err(_) => Result::Err(ParseError { code: 1 }),
                }
            }
        }

        impl FromStr for i8 {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<i8, ParseError> {
                let parsed: Result<i8, crate::std::str::ParseIntError> = s.parse();
                match parsed {
                    Result::Ok(value) => Result::Ok(value),
                    Result::Err(_) => Result::Err(ParseError { code: 1 }),
                }
            }
        }

        impl FromStr for i16 {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<i16, ParseError> {
                let parsed: Result<i16, crate::std::str::ParseIntError> = s.parse();
                match parsed {
                    Result::Ok(value) => Result::Ok(value),
                    Result::Err(_) => Result::Err(ParseError { code: 1 }),
                }
            }
        }

        impl FromStr for i32 {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<i32, ParseError> {
                let parsed: Result<i32, crate::std::str::ParseIntError> = s.parse();
                match parsed {
                    Result::Ok(value) => Result::Ok(value),
                    Result::Err(_) => Result::Err(ParseError { code: 1 }),
                }
            }
        }

        impl FromStr for i64 {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<i64, ParseError> {
                let parsed: Result<i64, crate::std::str::ParseIntError> = s.parse();
                match parsed {
                    Result::Ok(value) => Result::Ok(value),
                    Result::Err(_) => Result::Err(ParseError { code: 1 }),
                }
            }
        }

        impl FromStr for isize {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<isize, ParseError> {
                let parsed: Result<isize, crate::std::str::ParseIntError> = s.parse();
                match parsed {
                    Result::Ok(value) => Result::Ok(value),
                    Result::Err(_) => Result::Err(ParseError { code: 1 }),
                }
            }
        }

        /// One UTF-8 scalar at `at` in `text`, and its byte length: the lead
        /// byte's range gives the length, the continuation bytes the low six
        /// bits each. Text here is valid UTF-8 by construction (it arrived as
        /// a `&str`), so a sequence that does not decode reads as the
        /// replacement character one byte at a time rather than being
        /// re-validated.
        fn decode_at(text: &str, at: usize) -> (char, usize) {
            let bytes = text.as_bytes();
            let b0 = bytes[at] as u32;
            let (len, first) = if b0 < 0x80 {
                (1usize, b0)
            } else if b0 < 0xE0 {
                (2usize, b0 & 0x1F)
            } else if b0 < 0xF0 {
                (3usize, b0 & 0x0F)
            } else {
                (4usize, b0 & 0x07)
            };
            let mut cp = first;
            let mut i = 1usize;
            while i < len {
                cp = (cp << 6) | (bytes[at + i] as u32 & 0x3F);
                i += 1;
            }
            match char::from_u32(cp) {
                Some(c) => (c, len),
                None => ('\u{fffd}', 1),
            }
        }

        /// `core::str::CharIndices`: the byte index and scalar at each step of
        /// a text, with the unconsumed remainder under `as_str`. A struct of
        /// the text and the next index, walked by its own `next` — there is
        /// no `Iterator` trait here for it to implement, so `next` is an
        /// inherent method and a `for` loop over one is not its shape.
        #[derive(Clone, Debug)]
        pub struct CharIndices<'a> {
            text: &'a str,
            index: usize,
        }

        impl<'a> CharIndices<'a> {
            pub fn as_str(&self) -> &'a str {
                &self.text[self.index..]
            }

            pub fn next(&mut self) -> Option<(usize, char)> {
                if self.index >= self.text.len() {
                    return None;
                }
                let start = self.index;
                let (c, len) = decode_at(self.text, start);
                self.index += len;
                Some((start, c))
            }

            pub fn peekable(self) -> PeekableCharIndices<'a> {
                PeekableCharIndices { inner: self, peeked: None }
            }
        }

        /// `core::str::Chars`: the scalars of a text, one per step.
        #[derive(Clone, Debug)]
        pub struct Chars<'a> {
            text: &'a str,
            index: usize,
        }

        impl<'a> Chars<'a> {
            pub fn as_str(&self) -> &'a str {
                &self.text[self.index..]
            }

            pub fn next(&mut self) -> Option<char> {
                if self.index >= self.text.len() {
                    return None;
                }
                let (c, len) = decode_at(self.text, self.index);
                self.index += len;
                Some(c)
            }

            pub fn peekable(self) -> PeekableChars<'a> {
                PeekableChars { inner: self, peeked: None }
            }
        }

        /// A one-step lookahead over char indices: `peek` caches the next
        /// item by value (a borrowed peek cannot be spelled here), `next`
        /// hands the cache back first.
        pub struct PeekableCharIndices<'a> {
            inner: CharIndices<'a>,
            peeked: Option<(usize, char)>,
        }

        impl<'a> PeekableCharIndices<'a> {
            pub fn peek(&mut self) -> Option<(usize, char)> {
                if self.peeked.is_none() {
                    self.peeked = self.inner.next();
                }
                self.peeked
            }

            pub fn next(&mut self) -> Option<(usize, char)> {
                match self.peeked {
                    Some(v) => {
                        self.peeked = None;
                        Some(v)
                    }
                    None => self.inner.next(),
                }
            }
        }

        /// A one-step lookahead over chars, as above.
        pub struct PeekableChars<'a> {
            inner: Chars<'a>,
            peeked: Option<char>,
        }

        impl<'a> PeekableChars<'a> {
            pub fn peek(&mut self) -> Option<char> {
                if self.peeked.is_none() {
                    self.peeked = self.inner.next();
                }
                self.peeked
            }

            pub fn next(&mut self) -> Option<char> {
                match self.peeked {
                    Some(v) => {
                        self.peeked = None;
                        Some(v)
                    }
                    None => self.inner.next(),
                }
            }
        }

        // No inherent `impl str` here: registration refuses an inherent impl
        // for the unsized `str`, so `char_indices()`/`chars()` on a text are
        // the checker's calls into these constructors, by name.
        impl<'a> CharIndices<'a> {
            pub fn from_text(text: &'a str) -> CharIndices<'a> {
                CharIndices { text, index: 0 }
            }
        }

        impl<'a> Chars<'a> {
            pub fn from_text(text: &'a str) -> Chars<'a> {
                Chars { text, index: 0 }
            }
        }
    }

    /// `core::num`: the non-zero integer wrappers and `Wrapping`.
    ///
    /// `NonZeroU64` and `NonZeroUsize` are plain structs over their integer: a
    /// build of them is an ordinary value with a field, `get` reads it back, and
    /// `new` answers `None` for zero. rustc's versions carry a niche optimisation
    /// this build's layouts do not; `compiler/corpus/README.md` names that.
    pub mod num {
        pub struct Wrapping<T> {
            pub value: T,
        }

        #[derive(Copy, Clone)]
        pub struct NonZeroU64 {
            value: u64,
        }

        impl NonZeroU64 {
            /// The value is promised non-zero by the caller; there is no check in
            /// rustc's version either.
            pub fn new_unchecked(value: u64) -> NonZeroU64 {
                NonZeroU64 { value }
            }

            pub fn new(value: u64) -> Option<NonZeroU64> {
                if value == 0 {
                    None
                } else {
                    Some(NonZeroU64 { value })
                }
            }

            pub fn get(&self) -> u64 {
                self.value
            }

            pub fn leading_zeros(&self) -> u32 {
                self.value.leading_zeros()
            }

            pub fn trailing_zeros(&self) -> u32 {
                self.value.trailing_zeros()
            }
        }

        #[derive(Copy, Clone)]
        pub struct NonZeroUsize {
            value: usize,
        }

        impl NonZeroUsize {
            pub fn new_unchecked(value: usize) -> NonZeroUsize {
                NonZeroUsize { value }
            }

            pub fn new(value: usize) -> Option<NonZeroUsize> {
                if value == 0 {
                    None
                } else {
                    Some(NonZeroUsize { value })
                }
            }

            pub fn get(&self) -> usize {
                self.value
            }

            pub fn leading_zeros(&self) -> u32 {
                self.value.leading_zeros()
            }

            pub fn trailing_zeros(&self) -> u32 {
                self.value.trailing_zeros()
            }
        }
    }

    /// `core::ptr`: the non-null pointer wrapper.
    ///
    /// A `NonNull<T>` is one address, which this build stores as `*mut u8` and
    /// instantiates by any type: the pointer's pointee type is not carried, so
    /// `NonNull<u8>` and `NonNull<u64>` are the same eight bytes. `new_unchecked`
    /// takes the `*mut u8` a cast produced, `new` answers `None` for a null address,
    /// and `as_ptr`/`as_mut_ptr` hand the address back. `ptr::read`, `ptr::write`
    /// and the rest of the module's functions are not declared: a raw pointer to a
    /// type parameter is a shape this build does not lay out.
    pub mod ptr {
        pub struct NonNull<T> {
            pointer: *mut u8,
        }

        // Copy and Clone by hand rather than by derive: the derive adds `T: Copy`
        // to the impl, and the pointer is the only field — a `NonNull<NotCopy>` is
        // still two words that copy.
        impl<T> Copy for NonNull<T> {}

        impl<T> Clone for NonNull<T> {
            fn clone(&self) -> NonNull<T> {
                NonNull { pointer: self.pointer }
            }
        }

        impl<T> NonNull<T> {
            pub fn new_unchecked(pointer: *mut u8) -> NonNull<T> {
                NonNull { pointer }
            }

            pub fn new(pointer: *mut u8) -> Option<NonNull<T>> {
                if pointer as usize == 0 {
                    None
                } else {
                    Some(NonNull { pointer })
                }
            }

            pub fn as_ptr(&self) -> *mut u8 {
                self.pointer
            }

            pub fn as_mut_ptr(&mut self) -> *mut u8 {
                self.pointer
            }
        }
    }

    /// `core::usize` and `core::isize`: the modules rustc re-exports the
    /// primitives' constants under, so `use core::usize;` names one.
    pub mod usize {}

    pub mod isize {}

    /// `core::hint`: `unreachable_unchecked` is undefined behaviour in rustc,
    /// which is a promise this build cannot keep — the branch that calls it
    /// diverges here rather than falling through, so a program that reaches
    /// it stops instead of continuing on invented values.
    pub mod hint {
        pub unsafe fn unreachable_unchecked() -> ! {
            loop {}
        }
    }

    // `core::cmp::Ordering`: the three answers a derived `Ord` gives. It is a
    // nominal enum of its own — `Less`, `Equal`, `Greater`, in the order rustc
    // declares them — so a `match` over one is a `match` over an ordinary enum.
    pub mod cmp {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Ordering {
            Less,
            Equal,
            Greater,
        }
    }

    // `core::marker`: the auto traits a crate binds with an `unsafe impl`. rustc
    // derives both for every type whose fields are likewise, so an `unsafe impl`
    // exists to *remove* that implicit promise rather than add one; this build has
    // no threads, so the promise cannot be broken here and cannot be checked here.
    // The traits are declared, an `unsafe impl` of one binds, and a `T: Send` bound
    // admits any type — the honest reading of a single thread of control.
    pub mod marker {
        pub trait Send {}

        pub trait Sync {}
    }

    // `core::iter`: the trait a `for` loop and `Vec::from_iter` name. rustc's
    // `IntoIterator` has an item and an iterator type; this build declares both so a
    // bound like `I: IntoIterator<Item = T>` resolves and an associated-type binding
    // on it can be checked, and answers the impls from the shapes its `for` lowering
    // already walks (`Vec<T>`, `[T; N]`) rather than from `impl` blocks — a `for`
    // loop here is the lowering, not a call through the trait. A `&[T]`'s item is a
    // `&T`, which is not what this build's slice iteration binds, so that impl is
    // not claimed.
    pub mod iter {
        pub trait IntoIterator {
            type Item;
            type IntoIter;
            fn into_iter(self) -> Self::IntoIter;
        }


        /// One value, as a vector of one — rustc's `iter::once` in the materialised
        /// model this build's adapters use: a build script chains it with the
        /// `Vec`s it already has rather than over an iterator protocol.
        ///
        /// The declared return type is the argument's own and the body hands it back
        /// untouched, because every call is rewritten by the checker into the
        /// one-element vector it builds, so neither is ever reached. They cannot be
        /// written honestly: a `Vec` of a bare type parameter is not a type this
        /// build has.
        pub fn once<T>(value: T) -> T {
            value
        }
    }

    // `core::hash`: the sink a `Hash` implementation mixes a value into, and the
    // trait that mixes it. rustc's `Hasher` is a trait and `Hash::hash` is generic
    // over it; both are declarations here, and one implementation of the sink is
    // shipped, `Fnv`, which is 64-bit FNV-1a. rustc's `DefaultHasher` is SipHash-1-3
    // with a seed it randomises per process, so no program can name a hash value in
    // either compiler and the corpus compares the shape instead.
    //
    // Every method is required rather than defaulted: this build refuses a trait
    // method with a body, so a crate implementing `Hasher` writes each of them.
    pub mod hash {
        pub trait Hasher {
            fn write(&mut self, bytes: &[u8]);
            fn write_u8(&mut self, value: u8);
            fn write_u16(&mut self, value: u16);
            fn write_u32(&mut self, value: u32);
            fn write_u64(&mut self, value: u64);
            fn write_usize(&mut self, value: usize);
            fn write_i8(&mut self, value: i8);
            fn write_i16(&mut self, value: i16);
            fn write_i32(&mut self, value: i32);
            fn write_i64(&mut self, value: i64);
            fn write_isize(&mut self, value: isize);
            fn write_bool(&mut self, value: bool);
            fn write_str(&mut self, text: &str);
            fn finish(&self) -> u64;
        }

        pub struct Fnv {
            state: u64,
        }

        impl Fnv {
            pub fn new() -> Fnv {
                Fnv { state: 14695981039346656037 }
            }
        }

        impl Hasher for Fnv {
            fn write(&mut self, bytes: &[u8]) {
                let mut i: usize = 0;
                while i < bytes.len() {
                    self.state = (self.state ^ (bytes[i] as u64)).wrapping_mul(1099511628211);
                    i = i + 1;
                }
            }

            /// Eight little-endian bytes of the value, one at a time: the width is
            /// rustc's for `write_u64`, and the narrower writers spill through this
            /// one so an `u8` and its `u64` spelling mix the same bytes.
            fn write_u64(&mut self, value: u64) {
                let mut i: u64 = 0;
                while i < 8 {
                    let byte = (value >> (i * 8)) & 255;
                    self.state = (self.state ^ byte).wrapping_mul(1099511628211);
                    i = i + 1;
                }
            }

            fn write_u8(&mut self, value: u8) {
                self.write_u64(value as u64);
            }

            fn write_u16(&mut self, value: u16) {
                self.write_u64(value as u64);
            }

            fn write_u32(&mut self, value: u32) {
                self.write_u64(value as u64);
            }

            fn write_usize(&mut self, value: usize) {
                self.write_u64(value as u64);
            }

            fn write_i8(&mut self, value: i8) {
                self.write_u64(value as u64);
            }

            fn write_i16(&mut self, value: i16) {
                self.write_u64(value as u64);
            }

            fn write_i32(&mut self, value: i32) {
                self.write_u64(value as u64);
            }

            fn write_i64(&mut self, value: i64) {
                self.write_u64(value as u64);
            }

            fn write_isize(&mut self, value: isize) {
                self.write_u64(value as u64);
            }

            fn write_bool(&mut self, value: bool) {
                if value {
                    self.write_u64(1);
                } else {
                    self.write_u64(0);
                }
            }

            fn write_str(&mut self, text: &str) {
                let mut count: u64 = 0;
                for byte in text.bytes() {
                    self.state = (self.state ^ (byte as u64)).wrapping_mul(1099511628211);
                    count = count + 1;
                }
                self.state = (self.state ^ count).wrapping_mul(1099511628211);
            }

            fn finish(&self) -> u64 {
                self.state
            }
        }

        pub trait Hash {
            fn hash<H: Hasher>(&self, state: &mut H);
        }

        /// `impl Hash for str`: rustc's own impl, and the one a crate reaches when
        /// it hashes a string it only borrows — `self.as_str().hash(state)`. `str`
        /// here is the `&str` view this build spells as one value, so this impl is
        /// also the `&str` one; declaring both would be one type twice.
        impl Hash for str {
            fn hash<H: Hasher>(&self, state: &mut H) {
                state.write_str(self);
            }
        }
    }

    // The scalar leaves' own `Clone`, `Default` and `Hash`: the impls rustc's
    // core writes one by one. They are what a generic body dispatches to when
    // its parameter settles on a number — a derived `Clone` over `T` clones
    // through `T`'s impl at the instantiation, and without these rows there is
    // no method there to call. Hashing a wide integer mixes its low word, the
    // same narrowing the derived `Hash` already applies to an integer field;
    // a hash is only ever compared inside the program that mixes it.
    impl Clone for i8 { fn clone(&self) -> i8 { *self } }
    impl Clone for i16 { fn clone(&self) -> i16 { *self } }
    impl Clone for i32 { fn clone(&self) -> i32 { *self } }
    impl Clone for i64 { fn clone(&self) -> i64 { *self } }
    impl Clone for i128 { fn clone(&self) -> i128 { *self } }
    impl Clone for isize { fn clone(&self) -> isize { *self } }
    impl Clone for u8 { fn clone(&self) -> u8 { *self } }
    impl Clone for u16 { fn clone(&self) -> u16 { *self } }
    impl Clone for u32 { fn clone(&self) -> u32 { *self } }
    impl Clone for u64 { fn clone(&self) -> u64 { *self } }
    impl Clone for u128 { fn clone(&self) -> u128 { *self } }
    impl Clone for usize { fn clone(&self) -> usize { *self } }
    impl Clone for f32 { fn clone(&self) -> f32 { *self } }
    impl Clone for f64 { fn clone(&self) -> f64 { *self } }
    impl Clone for bool { fn clone(&self) -> bool { *self } }
    impl Clone for char { fn clone(&self) -> char { *self } }
    // No `Clone`/`Hash` for `String` here: a `&self` receiver on `String` is
    // not a reference this build spells, so both are dispatched by the
    // checker at the call (`clone` through `as_str`, `hash` through
    // `write_str`) rather than through an impl row.

    impl Default for i8 { fn default() -> i8 { 0 } }
    impl Default for i16 { fn default() -> i16 { 0 } }
    impl Default for i32 { fn default() -> i32 { 0 } }
    impl Default for i64 { fn default() -> i64 { 0 } }
    impl Default for i128 { fn default() -> i128 { 0 } }
    impl Default for isize { fn default() -> isize { 0 } }
    impl Default for u8 { fn default() -> u8 { 0 } }
    impl Default for u16 { fn default() -> u16 { 0 } }
    impl Default for u32 { fn default() -> u32 { 0 } }
    impl Default for u64 { fn default() -> u64 { 0 } }
    impl Default for u128 { fn default() -> u128 { 0 } }
    impl Default for usize { fn default() -> usize { 0 } }
    impl Default for f32 { fn default() -> f32 { 0.0 } }
    impl Default for f64 { fn default() -> f64 { 0.0 } }
    impl Default for bool { fn default() -> bool { false } }
    impl Default for char { fn default() -> char { '\0' } }
    impl Default for String { fn default() -> String { String::new() } }

    impl crate::core::hash::Hash for i8 { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_i8(*self); } }
    impl crate::core::hash::Hash for i16 { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_i16(*self); } }
    impl crate::core::hash::Hash for i32 { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_i32(*self); } }
    impl crate::core::hash::Hash for i64 { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_i64(*self); } }
    impl crate::core::hash::Hash for i128 { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_i64(*self as i64); } }
    impl crate::core::hash::Hash for isize { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_isize(*self); } }
    impl crate::core::hash::Hash for u8 { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_u8(*self); } }
    impl crate::core::hash::Hash for u16 { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_u16(*self); } }
    impl crate::core::hash::Hash for u32 { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_u32(*self); } }
    impl crate::core::hash::Hash for u64 { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_u64(*self); } }
    impl crate::core::hash::Hash for u128 { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_u64(*self as u64); } }
    impl crate::core::hash::Hash for usize { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_usize(*self); } }
    impl crate::core::hash::Hash for bool { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_bool(*self); } }
    impl crate::core::hash::Hash for char { fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) { state.write_u32(*self as u32); } }

    // `core::error::Error`: the trait an error type is, and the one a program
    // names when it returns `Box<dyn Error>`. Its `description` is rustc's own
    // pre-1.42 method — the superseded spelling of `source` — kept because it is
    // the trait's one method that is not a supertrait's, which is what lets a
    // `dyn Error` demonstrate dispatch through both its own vtable slots and a
    // flattened supertrait's.
    pub mod error {
        pub trait Error: Debug + Display {
            fn description(&self) -> &str;
        }
    }
}

/// The `alloc` crate's surface, bound by an `extern crate alloc;` in the crate
/// being compiled. It is a module of the crate root with an internal name, and the
/// `extern crate` item binds the name `alloc` to it, so a crate that never writes
/// the item cannot reach it — rustc's rule for a sysroot crate that is not in the
/// extern prelude.
pub mod __busty_alloc_crate {
    /// `alloc::vec`, `alloc::string` and `alloc::boxed`: the modules `Vec`,
    /// `String` and `Box` are imported from. The three types are builtins of this
    /// compiler rather than declarations here, so a `use` of one binds the name the
    /// prelude already provides.
    pub mod vec {}

    pub mod string {
        /// `alloc::string::ToString`: declared so the import resolves; the
        /// blanket `Display` impl rustc gives it is not written here, because
        /// a `&self` receiver on a type parameter is refused at resolve in
        /// this build — a `.to_string()` call on a `Display` value is the
        /// remaining gap (heck's wrappers convert through it).
        pub trait ToString {
            fn to_string(&self) -> String;
        }
    }

    pub mod boxed {}

    /// `alloc::fmt`: the formatter surface re-exported from `core::fmt`, which
    /// is where this build declares it. heck's wrappers write through it.
    pub mod fmt {
        pub use crate::core::fmt::{Display, Formatter, Result};
    }

    /// `alloc::borrow`: what heck's case traits are bounded by. `ToOwned`'s
    /// one owned answer this surface needs is text: a `str` owns a `String`,
    /// and a `String` owns itself by copy.
    pub mod borrow {
        pub trait ToOwned {
            type Owned;
            fn to_owned(&self) -> Self::Owned;
        }

        impl ToOwned for str {
            type Owned = String;
            fn to_owned(&self) -> String {
                String::from(self)
            }
        }

    }

    /// `alloc::alloc`: the raw allocator a crate that manages its own bytes calls.
    /// rustc's module also carries `Global`, `Layout`'s error type and more; what is
    /// here is `Layout` and the three entry points a container's own representation
    /// uses.
    pub mod alloc {
        /// A size and an alignment: the two words an allocation is requested with.
        #[derive(Copy, Clone)]
        pub struct Layout {
            size: usize,
            align: usize,
        }

        impl Layout {
            /// The caller promises `align` is a power of two; rustc does not check it
            /// here either.
            pub fn from_size_align_unchecked(size: usize, align: usize) -> Layout {
                Layout { size, align }
            }

            pub fn size(&self) -> usize {
                self.size
            }

            pub fn align(&self) -> usize {
                self.align
            }
        }

        /// One allocation of `layout.size()` bytes. A null return means the
        /// allocator refused; `handle_alloc_error` is what a caller does next.
        pub fn alloc(layout: Layout) -> *mut u8 {
            __busty_raw_alloc(layout.size())
        }

        /// Release a block `alloc` answered for the same layout.
        pub fn dealloc(ptr: *mut u8, layout: Layout) {
            __busty_raw_dealloc(ptr)
        }

        /// End the process because an allocation failed: rustc aborts; this ends
        /// with the same status a panic leaves (101) and names nothing, which is
        /// what its handler prints to stderr and no rig compares.
        pub fn handle_alloc_error(layout: Layout) {
            __busty_raw_alloc_error(layout.size())
        }

        fn __busty_raw_alloc(size: usize) -> *mut u8 {
            loop {}
        }

        fn __busty_raw_dealloc(ptr: *mut u8) {
            loop {}
        }

        fn __busty_raw_alloc_error(size: usize) {
            loop {}
        }
    }
}

"#;
