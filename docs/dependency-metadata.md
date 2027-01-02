# Dependency metadata, rlibs, build scripts and tests

This is what a `cargo build` with `RUSTC=bustc` needs once a crate has a
dependency, a build script or a test target. Everything here is exercised by
`scripts/cargo_plumbing.py`, which drives cargo through each scenario with bustc
and, where the source is portable, with the toolchain's own rustc, and compares
the output.

## Why our own `.rmeta` format

rustc's `.rmeta` is an unstable, version-locked encoding. Reading it is a separate
job (and it is the reason `busty-meta::read_rustc_meta` exists and returns
`NotBuilt`). A crate compiled **by this compiler** does not need to speak rustc's
format to be useful: cargo hands the dependent the artifact the first invocation
wrote, so this compiler writes its own image beside that artifact and reads it
back.

The image is `BUSTYMETA26`, line-oriented text. Text because a reader has to be
readable when it goes wrong: a build that cannot read a dependency names the
record it stopped at, and a byte dump names nothing.

```
BUSTYMETA26
crate	helper
fn	poke	busty_helper_<hash>_1425		i64	unsafe
method	Point	new	busty_helper_<hash>_1427	-		i64,i64	Point	safe
method	Point	raw	busty_helper_<hash>_1428	-	&self	&Point	i64	unsafe
trait-impl	Base	Point		
trait-method	1	Named	Point	name	busty_helper_<hash>_1431	-	&self		str	safe
struct	Point	busty_helper_<hash>_1421		c	-	Point=0{+x=i64|+y=i64}
struct	Aligned	busty_helper_<hash>_1422		a16	-	Aligned=0{+n=u8}
struct	Arr	busty_helper_<hash>_1426		+-	-	Arr=0{+data=[u8;@0]}
union	Bits	busty_helper_<hash>_1423		c	-	Bits=0{+whole=u64}
enum	Code	busty_helper_<hash>_1424		-	x	Ok=200	Moved=301
link	libleaf-1a2b3c4d.rlib
mod	geo
trait	Base					whole		-		-		safe
trait	Named		name|title	title		whole	Base	WIDTH:u64=i7|NAME:str=?	private::Sealed	safe
reexport	Token	geo::Token
macro	twice
macro-reexport	__private::format	format
withheld	pair	unspellable
```

Those five lines are the whole of one crate's surface for the shape they describe,
and every field in them is read positionally — a record's field count is part of
the version, which is why adding one is a `BUSTYMETA` bump and never a quiet
trailing field.

A bump also moves `bustc -vV`, which carries `metadata-format: BUSTYMETA<N>` beside
the two `runtime:` lines. That line is not documentation: cargo hashes the
compiler's `-vV` into the fingerprint of everything it builds, so the bump makes
cargo rebuild every dependency itself, with a new artifact name. A bump that left
`-vV` byte-identical would be invisible to cargo — the dependency would keep its
older image, the reader would refuse it with `rebuild the dependency`, and
`cargo build` would report `Finished` with that image still in place.

A field is `+name=type` for a public field and `-name=type` for a private one,
joined by `|`: none of `+ - = |` occurs in the type grammar, so a field's type
(`[i64; 4]`, `geo::Point`, `Vec<u8>`) can never be split inside itself.

A `struct`, `enum` or `union` record carries one field a layout cannot: `x` for a
declaration written `#[non_exhaustive]`, `-` for one that is not. The attribute
decides nothing inside the crate that wrote it — that crate builds and matches the
type whole — so the only place it is answerable is a dependent, where a struct
expression is `E0639` and a `match` without a wildcard arm is `E0004`.

A declaration parameter is `-` for one with no default, the default's own type
otherwise, and `+` in front when the position stands for a **value** rather than a
type (`struct Arr<const N: usize>`), so `+-` is a const parameter with no default.
No type begins with `+`, so the marker can never be read as part of one. An array
whose length is that parameter is spelled `[T;@N]`: `@` is not a digit, so it can
never be read as a length that names a value. Without the marker a dependent's
`helper::Arr<4>` was "a constant where a type was expected", which refused the
whole shape.

An `opaque:<size>/<align>` field type is a type the image could not name, carried
as the layout it has. It appears **only** on a private field: a dependent may not
read that field or construct one, so the field's name is nothing to it, while the
size and alignment are everything — they are what lays out the struct that holds
it. `ryu::Buffer` is the case (`bytes: [MaybeUninit<u8>; 24]`), and one layout is
one placeholder def in the dependent, so two private fields of a shape share it. A
public field of an unnameable type is a different question and still takes the
whole type out of the image: a dependent could have written that name, and
answering it with a shape that has no name would be an answer to something else.

Each `fn` record is the path a dependent spells, the **symbol** the dependency
exported, the registered signature, and whether the declaration was written
`unsafe` (`safe` or `unsafe`, last and never empty). The safety is the dependent's
whole question at a call site: it is the bit the callee's def row carries and the
one an `unsafe`-block check asks, so a dependency's `pub unsafe fn` used to be
callable from a dependent with no block at all. `method`, `trait-method` and
`trait` records end in the same field — on a `trait` it is whether the declaration
was written `unsafe trait`, which is the fact a dependent's own `impl` is held to
(rustc's `E0200` for a plain `impl` of one, `E0199` for an `unsafe impl` of any
other). Types are one token each (`i64`, `str`,
`[u8]`, `[mut u8]`, `Vec<T>`, `Option<T>`, `[T;N]`, `&a::B`, `a::B`). A `fn` that
declares type parameters of its own is **not** in the image: its signature names them
(`param:0`), this build emits no body for an instantiation it never made, and a
dependent that reads the record as a signature gets a type variable no argument can
supply — `dep::id(3u8)` answered `expected {type parameter}, found u8` about a program
rustc runs. It is recorded as `withheld … generic`, so a call is refused by shape.
`struct` and
`enum` records carry field names, types and visibility so a dependent can build a
local def row, layout and field table, and — since `BUSTYMETA11` — the
declaration's **parameters** between the symbol and the first variant: one field,
`|`-joined, `-` for a parameter that declares no default and the default's own
spelling for one that does.

```
struct	Impossible	busty_dep_<hash>_67	-|-	Impossible{-t=param:0|-e=param:1}
```

A field whose type is one of those parameters is spelled `param:<position>` rather
than `opaque:<size>/<align>`, so a dependent's instantiation is that declaration's
shape and not its parameters' widest: `Impossible<u8, u8>` is two bytes because its
two fields are its two parameters. The opaque spelling keeps its own job — a field
whose type the image cannot spell at all — and the parameter list is what an
`E0107` is answered from, so a dependent writing the wrong number of arguments is
told the number the declaration declares.

The field after the parameters is the type's **`#[repr]`**, and it is what a
dependent builds the layout from: `-` for a declaration that wrote none, else
`c` (`repr(C)`, declaration order), `t` (`repr(transparent)`) and `a<N>`
(`repr(align(N))`) joined by `.` — `c`, `t.a16`. It is the one field in this record
that is not about what the type *is* but about where its bytes are, and without it
a dependent re-derived the layout from field order: a `#[repr(C)]` struct was
reordered by its dependent, and a `#[repr(align(16))]` type was refused outright
(see below).

Each variant carries its **discriminant** as `name=<value>` before its brackets —
`Ok=200`, `Moved=301`, `A(u8)=0`. It is written for every variant, not only for an
enum that writes some, because a dependent that numbered the variants itself was
right only until one of them was written `= 200`, and `E::Moved as i64` reads that
number.

A **union** is its own record kind with a struct's field list: every field starts
at offset 0, and a read of one is `unsafe`. It was dropped from the image until
`BUSTYMETA13` — silently, because the withheld walk covers types the image
*excludes* and a union was in the kept set — so a dependent met `E0432 cannot find
type` about a type its dependency exports.

The symbol is in the image because it cannot be derived: it is
`busty_<artifact stem>_<def>`, and `<def>` belongs to the compilation that produced
the crate.

A `link` record names an archive the crate was itself linked against. Cargo hands
a build only the **direct** dependencies as `--extern`, so a three-crate graph
(`app` → `mid` → `leaf`) gives `app` one `--extern mid=…`; the dependent's link
walk follows the records transitively, resolving each name in the `-L` search
paths and the archive's own directory, which is how rustc's metadata carries the
same fact.

A `method` record is one inherent method or associated function of a type the
image carries, because a type is reached through its own name and not through a
module: `Point::new` is no entry in any module's value namespace, so a `fn` record
cannot name it. The record names the type it hangs from, the method's own name,
its symbol, its receiver (`self`, `&self`, `&mut self`, or `-` for an associated
function) and its signature with the receiver first, the way a call lowers the
receiver into argument zero. A dependent attaches it to the def it made for that
type, so `Point::new(…)` and `p.norm1()` resolve the way the crate's own methods
do. The receiver is carried separately from the signature because `&self` in the
first parameter position and an associated function whose first argument is of
the type write the same type token, and only one of them is a method a `.` call
can reach.

A method that declares **type parameters of its own** carries them, in the field
between its symbol and its receiver — one entry per parameter, `-` for one with no
default, exactly the list a `fn` record writes. `proc_macro2`'s
`fn extend<I: IntoIterator<Item = TokenTree>>(&mut self, tokens: I)` is the shape
this exists for: a dependent cannot write the call at all unless it knows the
method takes one argument of its own, and the record spells that parameter as
`param:<pos>` for the dependent to substitute. The body crosses in the side body
file under `<Self>::<name>` — `TokenStream::extend` — because a parameter with no
bound type has no object to emit, so the dependent compiles the instantiation
itself, exactly as it does for a free generic function.

A generic method is published only when its body crossed. If the side file could
not carry it, the row is **withheld by name** and the reason travels beside the
shape: the `withheld` record says `generic`, and a `withheld-why` record carries
the writer's own sentence — `a \`for\` loop over \`{type parameter}\`` — so the
dependent's refusal names the statement that stopped the body rather than the layer
above it. Publishing the row without the body would let the call resolve and fail
at the instantiation, which is a refusal about the wrong thing.

Two shapes stay out of a `method` record and are recorded as `withheld`: a method
that sits in an **`impl`** that declares type parameters (one argument list cannot
name both lists as `param:<pos>`), and one whose signature names a type the image
cannot spell.

Since `BUSTYMETA24` a signature may spell `Cow<str>` as `Cow<str>`. It has a token
of its own rather than an `Adt` path because a path carries no arguments, and the
concrete instantiation is the type an opaque `impl Display` settled to
(`clap_lex`'s `ParsedArg::display`). A `BUSTYMETA23` reader has no token for it
and withholds the method.

A `trait-method` record is one method of an `impl` of a trait the crate publishes,
which is what makes `impl ToKebabCase for str` in a dependency answerable. Its
fields are the index of the `trait-impl` record it belongs to (`-` when the image
did not carry one), the trait's public path, the **self type**, the name, the
symbol, the receiver, the parameters written after the receiver, the return, the
safety token, and — since `BUSTYMETA22` — a **`sized`/`any`** token: `where Self:
Sized` on the declaration takes no vtable slot, and a dependent that rebuilt a
trait object's table from the declaration's method list without that fact would
shift every slot after the restricted one. Two differences from a `method` record
are deliberate:

- The self type is a token, not a type: `str`, a primitive's own name, `String`,
  `bool`, `char`, a path the image's `struct` records carry, or — since `BUSTYMETA23` —
  a **trait object** written `dyn <trait path>` with its `+ Send`/`+ Sync` markers, which
  is the type an `impl Display for dyn Expected` is keyed on. A `MetaTy` never
  spells the bare unsized `str` an `impl … for str` names. The path may name
  **another image's** type: a crate that writes `impl ItsTrait for dep::X` is the
  authority for the method it defines and `dep` for the type, so the record carries
  `dep::X` and the dependent resolves it through `dep`'s own image. That is why the
  images are read in dependency order rather than in cargo's alphabetical one —
  `quote`'s ten `impl`s for `proc_macro2`'s types are exactly this shape, and they
  are what blocked `syn`. The path may equally name **a type this compiler ships** —
  `core::ffi::CStr` and `std::ffi::CString` are `quote`'s two `impl ToTokens` rows —
  and the dependent resolves it through its own floor: the reader's rule that a path
  rooted in a module with a `mod` item behind it is a local name excepts `core` and
  `std`, which the driver splices beside the crate root so no crate can declare
  either. When the dependent's own text never names the module such a path lives in,
  the **images it reads** demand that surface fragment by the same rule the crate's
  own words do (`std::ffi` for `std::ffi::CString`), so the row is carried rather
  than withheld and warned about for a type the dependent could have named.

- The parameters start *after* the receiver, because the receiver is the self type
  under a kind the record already carries and `&u32` / `&String` are references the
  type grammar has no spelling for. A reader rebuilds the receiver and puts it
  first, where a call lowers it, so one spelling of the self type serves both.

The trait's path is the one the crate publishes it under: a trait written in a
private module and re-exported (`mod kebab; pub use kebab::ToKebabCase;`) is carried
under the re-export, because that is the only path a dependent may name. A dependent
binds each row as a method of the trait it already published, so the ordinary method
lookup finds it — including the trait-in-scope rule, because the caller still has to
import the trait, as rustc asks.

**Since `BUSTYMETA22` the declaration writes rows too**: one `trait-method` per
method it declares, with the `trait-impl` index written `-` and the **self type
written `Self`**. The `trait` record has always carried its methods' *names* and
which are provided, and a name is not a signature: without these rows a dependent
could not type a call through a `dyn` of an imported trait, and the declaration's
order — which is a trait object's vtable order — could not say which methods take a
slot. The rows land in the reader's `TraitDef::declared_methods`, in the image's
order, with their receiver, parameters, return and `sized_self`; the dispatch that
consumes them is a change of its own, so nothing reads the list yet.

```
trait-method	-	Expected	Self	weight	-	&self		u32	safe	any
```

What stays out of a `trait-method` record is what stays out of a `method` one, plus
three shapes of its own: a method whose **`impl`** declares type parameters (a
blanket `impl<T: ?Sized + ToSnakeCase> ToSnekCase for T`), a signature naming an associated
type the floor cannot answer — `fn to_kebab_case(&self) -> Self::Owned` is carried
because `<str as ToOwned>::Owned` is `String`, and one nothing answers keeps the
refusal it had — and a **provided** method, the one a trait declares with a body and
an impl inherits without writing. Only the method rows an impl block writes are
carried, because a carried row names the symbol of a body this crate emitted; a
defaulted method's body is the declaration's, and a call to one through a
dependency's impl still refuses **by name** — `BUSTY002`, naming the trait and the
crate — rather than answering `E0599` for a method rustc resolves. (An `impl` of a
**shipped** trait — `Clone`, `Debug` — is carried under the path a program writes,
which is what makes a `#[derive]` in a dependency answerable; the writer spells
that path for every impl that is not the floor's own.)

A `mod` record is a public module path a dependent's `use` may pass *through* — it
carries no items of its own, and without it `use dep::geo;` is a name that does not
exist however public the module is. A `trait` record is a public trait's path and
the **shape** of its declaration: the methods it writes, which of those it provides
a body for, the associated types it names, whether the defining crate read the
declaration whole, the bounds written after its colon, and the *marker* bounds by
name (`Copy`). The two lists after `whole` are what hold a dependent's
`impl DepTrait for Local` to the declaration's supertraits, and what makes a bound
`T: DepTrait` imply them: a bound is spelled `path`, `path?` when its arguments
were a shape the image could not spell, or `path(arg,Name=ty)` — `Self` written as
the declaring trait's own `param:0`. Without them a program rustc refuses with
`E0277` compiled, ran and printed the right answer.

A bound whose **path** no dependent can name — the sealed idiom,
`pub trait Widget: private::Sealed` — cannot cross as a bound, because the path
names a module the declaring crate keeps private. The fact that the declaration
wrote one crosses instead, by the name the declaring crate gave the trait, in the
field after the constants: nothing outside the crate can ever satisfy it, so
`impl helper::Widget for S` here is `E0277` and never a promise kept. A writer that dropped the bound instead accepted the `impl`,
which is the one direction of this class that is worse than a refusal.

The field after the bounds is the declaration's **associated constants**, written
`name:type` for a required one and `name:type=value` for a provided one, with `?`
in place of the value when the initialiser is not a scalar this image folds (a
`&'static str`, an aggregate, a default that names `Self`). An `impl` here owes
every required one — leaving one out is `E0046`, rustc's missing-item code — and a
read of `<S as Trait>::NAME` answers the provided value. A row without them
accepted the incomplete impl and answered `E0599` for a constant the trait does
declare. The shape is what an `impl` of the trait **in a dependent** is
judged against — a method the declaration never wrote is `E0407`, one it requires
and the block leaves out is `E0046` (a provided one may be left out), and a binding
for an associated type is a member (`E0437`) rather than a name the declaration does
not have. Signatures stay out, so a call through a binding the dependent *writes* is
still the local impl's, and a call into the dependency's own impl through a generic
method stays refused by name. A `reexport` record is a path a `pub use` created, with the path the crate
itself knows the item by — a dependent may spell either, and the writer emits one
only when the thing it names is carried. A `reexport` whose target starts with `::`
names an item the **compiler ships**: the image cannot carry that declaration, but
every crate this build compiles is spliced with the same surface, so the record
carries the absolute path and the dependent walks it in its own tree. That is what
makes a dependency's `pub use std::result::Result` nameable through the crate that
re-exported it — serde_core's `__private::Result` is exactly that spelling. It is
also the record for a builtin collection type a `pub use` names: `pub use
std::vec::Vec;` binds no def, so the image writes `lib::Vec` with target
`::std::vec::Vec`, and a dependent's `dep::lib::Vec<u32>` and `use dep::lib::Vec;`
answer the same builtin the exporting crate's own path answered.

A `reexport-crate` record is the same shape one rung up: `pub use quote;` gives a
**whole crate root** a path in this crate's surface (`syn` writes it inside
`pub mod __private`), and the root is another crate's, so no path in this image
reaches it. The record carries the crate's name, and the dependent resolves the
path to that crate — its own `--extern` image when cargo handed it over, and
otherwise the archive this crate was linked against (the image's `link` records say
which one, and the reader finds it in the `-L` paths). A re-exported crate the
dependent cannot find at all is `withheld … foreign`, never a name that resolves to
a module of the dependent's own. A A `proc-macro-reexport` record is a derive or other macro a crate re-exported
out of a **proc-macro crate it links**: `clap`'s `pub use clap_derive::{Args,
Parser}` makes `clap::Parser` a derive a dependent may write, and a dependent
handed only `clap` has no `--extern clap_derive` of its own. The record carries
the path the `pub use` gave, the proc-macro crate's name, the macro's name and
the dylib file the declaring crate linked it from (`libclap_derive-<hash>.so`);
the reader finds that file beside the archive that carried the record and opens
it, so the dependent expands the derive without cargo ever passing the crate.
A `macro-reexport` record is a macro a crate re-exported out of a
crate this compiler **ships**: `pub use alloc::format;` and
`pub use core::{concat, format_args, stringify};` are anyhow's `__private` module,
and its `bail!` expands to `::anyhow::__private::format_args!` / `format!`. The
record carries the path the `pub use` gave — `__private::format`, or `concat` at
the crate root — and the shipped macro that path expands as, which differ when the
re-export renamed it (`pub use alloc::format as fmt;`). Nothing of the macro
crosses, because a shipped macro is one every crate this build compiles already
has: a dependent answers `dep::__private::format!` by expanding `format!`. It is a
kind of its own rather than a `reexport`, because the name is in the macro
namespace and a dependent's answer to it is an expansion, not a declaration to
resolve. A `macro` record is a `#[macro_export]`
name and nothing else, because a macro's tokens are not a type or an item.

A `withheld` record is the opposite of a carried item: a public name the crate
**does** export and the image could not spell, with the shape that stopped it —
`generic`, `unspellable` (a signature or a field names a type only its own crate
can name), `alias` (a `type` alias whose right-hand side this image cannot
spell), `static` (a place rather than a value),
`module` (a module a `pub use` reached through a private one) or `foreign` (an
item another crate declares and this one re-exports). It exists so the
dependent's diagnostic can name the shape. Silence here would read as "no such
item", which is the worst answer available: it claims the dependency does not
export a name it does. Every walk that can skip a **public** name writes one of
these; a name inside a private module is not part of the surface and is not
recorded, because rustc gives `E0603` for it too.

An `alias` record is the other half of that walk, and it is what a `use dep::Result;`
binds. It carries the path, the parameters the declaration writes with the default
each declares (`-` for none), and the right-hand side spelled like a type in a
signature: `alias	Result	-|Error	Result<param:0,param:1>` is
`pub type Result<T, E = Error> = core::result::Result<T, E>`. A parameter is
`param:N` by its position, so a dependent expands the alias with the arguments it
wrote and the defaults it left out.

A `pub use` is also part of the surface: when the item it names sits in a private
module of this crate, the re-export path is the only public path there is, so the
item is published **under that path** (with the symbol the dependency emitted)
rather than recorded as an alias to a path the image does not carry.

A **glob** re-export (`mod color; pub use color::*;`) is a re-export of a *set*, and
the image has no glob in it: each name the glob bound is a re-export of its own, with
the same rules as a written one. Only a name the glob still holds is written — a
local declaration or an explicit `use` shadows a glob in its namespace, and a name
two globs disagree about is bound to nothing at all — and only a `pub` item is
re-exported publicly. A crate that flattens its whole API this way (`anstyle`
publishes `Color`, `Style`, `Effects`, … and nothing else) otherwise carries an empty
image: no record and no `withheld` line, which is the one answer this format exists
to avoid.

The set of types the image carries is closed to a fixpoint over the **declared and
the re-exported types together**, which is what makes the order a crate writes its
types in decide nothing. `enum Color { Ansi(AnsiColor) }` declared above `AnsiColor`,
and `struct Envelope { point: Point }` above `Point`, are both carried, because
neither a module boundary nor a line number is a reason a type's field cannot be
spelled.

One shape used to be refused where rustc resolves it, and is now published:

- **A module a `pub use` reached through a private module** (`mod internal { pub
  mod sub { … } } pub use internal::sub;`) — the declaration's own path is not one
  a dependent can write, so the image publishes the module, and the public items
  inside it, under the re-export's path. `serde_core` publishes its helper modules
  that way (`pub mod __private { pub use crate::private::*; }` names
  `__private::string`), and `serde` imports `__private230::string::from_utf8_lossy`
  through it. A module that is only declared, never re-exported, stays out of the
  image: a name inside a private module is not part of the surface.

An item another crate declares and this crate re-exports (`pub use leaf::make;`)
is carried as a `reexport` whose target starts with `::` and walks the owning
crate's image (`::leaf::make`), so the dependent resolves it through that image
(directly or transitively).

So a path a dependent wrote into a dependency is answered from what the image
*has*, in this order:

| the dependency | the dependent gets |
|---|---|
| carries the item | the item |
| exports it, image withholds it | `BUSTY002`, naming the shape that withheld it |
| exports a macro of that name | `BUSTY002`, naming it as a macro |
| does not export it at all | `E0432`/`E0425`, the codes rustc gives |

**A call to a method of a dependency's trait** resolves through the `trait-method`
records: the impl the call runs is the dependency's own, and its symbol is the one
the record names, so the call compiles to that body. Three shapes no record covers
and the call is still refused **by name**, naming the trait and the crate instead of
rustc's `E0599`, which would claim no such method exists: a **generic** impl (a
blanket `impl<T: ?Sized + ToSnakeCase> ToSnekCase for T`), a signature naming an
associated type the floor cannot answer, and a **generic method of a carried impl** —
`proc-macro2`'s `impl Extend<TokenTree> for TokenStream`, whose `extend` declares a
type parameter of its own. The third is a `trait-impl` row the image *does* carry, so
`s.extend(…)` has a satisfied obligation and no row to run, and the sentence names
the method, the type, the trait as the record spelled it (`core::iter::Extend`) and
the crate. A name the trait does not declare keeps rustc's `E0599`, because the
refusal is only true about a member.

A method of such an impl that stays out of the image writes a `withheld` record of
its own — `withheld	TokenStream::extend	generic` — the same record an inherent method
gets, so the *path* spelling (`TokenStream::extend(&mut ts, …)`) is refused by name
too.

**An `impl` of a shipped trait** crosses too, when its methods' signatures are shapes
the image spells: a dependency's `#[derive(Clone)]` is carried as
`trait-method	Clone	S	clone	<symbol>	&self		S`, and a dependent's `s.clone()`
runs the impl the dependency compiled. Two spellings of the trait's path are
deliberate: a trait this build **synthesises** with no declaration of its own
(`Clone`, `Default`, `PartialEq`, `AsRef`) is carried under the bare name a program
writes, because it is in no module and has no def until something mentions it; a
trait the floor **declares** (`alloc::borrow::ToOwned`) keeps the path its module
gives it. The reader materialises the synthesised row on demand, which is the same
row an `impl` of the name materialises in the crate's own source.

The floor's own impls — `Clone for i8`, `ToOwned for String` — are never carried:
they are the dependent's already, and their symbols are not the dependency's.

**A signature may name a type the compiler ships.** `Debug`'s and `Display`'s
method is `fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), Error>`, and `Formatter`
and `Result` are the floor's types rather than the dependency's — so the image
spells them by the path a program writes:

    trait-method	core::fmt::Debug	S	fmt	<symbol>	&self	&mut core::fmt::Formatter	core::fmt::Result

That is an ordinary `MetaTy::Ref` and `MetaTy::Adt`, not a new record kind: the
dependent resolves the path through its own floor, and the spelling costs nothing
because both crates' `Formatter` is the same floor type. **Every** walk that writes a
type uses it — a `fn` record, an inherent method, a carried trait method, a `const`
and a public field — because the question is the same one in each, and the reader
resolves every one of those record kinds' paths through the floor before it decodes
a row. So a dependency may export `pub fn e_id() -> core::any::TypeId`, and a
dependent may call it and pass a `TypeId` back in.

The value of it is that a dependent formats a value whose impl lives elsewhere:
`println!("{:?}", s)` on a dependency's `#[derive(Debug)]` struct prints the struct,
and the dependent's formatter and the dependency's compiled `fmt` agree on the
pointer they share. That agreement is what the row asserts against rustc's own
output, not merely that the call compiles.

A dependency's impl crosses as a **`trait-impl` record** — the trait, the arguments
the header wrote after its name, the type it is for, and the associated types the
block binds — with its methods beside it as `trait-method` rows that name the impl
record they belong to by index:

    trait-impl	core::convert::From	B	A	
    trait-method	0	core::convert::From	B	from	<symbol>	-	A	B
    trait-impl	core::iter::Iterator	CounterIter		Item=u8
    trait-method	1	core::iter::Iterator	CounterIter	next	<symbol>	&mut self		Option<u8>

The impl record is the row an **obligation** is answered from, and a method row is not
one: `A: Into<B>`, `It: Iterator`, `Counter: IntoIterator`, `S: Copy` are all questions
about an impl, and until `BUSTYMETA12` this image carried none — so a dependent's
`s.fmt(f)` worked and `a.into()` was `E0599 no method named into`, `for v in counter`
was `E0277 the associated type Item has no binding`, and a foreign `Copy` type used
twice was `E0382 use of moved value`. Every impl whose trait arguments were not its own
self type was dropped outright, which is every `impl From<A> for B` in the language.

The trait arguments are not decoration. An **operator** selects its impl by the *right
operand* (`impl PartialEq<B> for A` answers `a == b` only for `B = b`) and a conversion
selects by the source type (`impl From<A> for B` answers `B: From<A>` and not
`B: From<C>`), so a row that lost them would run a different body than rustc. `assoc`
is the binding a projection reads (`type Item = u8`, `type Err = ()`), and it is what
makes a `for` loop's element type or a `?` conversion's error type nameable.

The block's own `params` are not carried on a `trait-impl` row: an impl that declares
parameters is a body a dependent's instantiation would have to be produced from, which
this image did not do, so such an impl was not written at all. One generic impl leaves a
marker instead: a blanket `PartialEq<T: ?Sized + AsRef<str>>` for a type writes
`text-eq	<self>`, so a dependent can compare the value with text through its `Display`
text (`proc-macro2`'s `Ident` compared with `&str`). And a generic impl whose self type is
its single parameter writes `blanket	<trait>	<args>	<bounds>`: a dependent satisfies
`X: Trait` from the listed bounds (`impl<T: ?Sized + ToTokens> Spanned for T` lets `syn`'s
`Type` be `Spanned`). A `trait-impl` row whose self type or trait the image does not name
is likewise absent — a retained method row is still answerable by trait and self type, and
an obligation through it is refused rather than answered with a body this crate cannot run.

**Since `BUSTYMETA26` a generic impl keyed on a container crosses with its methods**
and each method's body in the side file: `quote`'s
`impl<T: ToTokens> ToTokens for Option<T>` is the shape `syn` needs. The header writes
`generic-impl	<trait>	<self>	<args>	<assoc>	<bounds>	<calls>` where the self type carries
`param:<pos>` (`Option<param:0>`) and the bounds are the parameter's, `;`-separated per
parameter with `|` between bounds. Since `BUSTYMETA30` a parameter with no bounds is
written `-`, so an all-empty parameter list keeps its length rather than reading back as
none. Since `BUSTYMETA34` the last field carries each parameter's callable bound
(`FnOnce:fn(&ParseBuffer)->Result<param:0,Error>`), which is what settles `T` in
`F::Output` for `impl<F: FnOnce(..) -> T, T> Parser for F`. Its methods are `generic-trait-method` rows with the same shape as a `trait-method`
row, their `impl_ix` naming the `generic-impl` record,
and the method's body is filed under `<self>::<name>#<symbol>` like a generic
function's (`Option<param:0>::to_tokens#...`). A dependent registers the impl with its
parameter and bounds, so `Option<X>: Trait` is answered by `X: Trait`, and a call on
the container selects the method row, instantiates the carried body at the concrete
argument and emits the clone under its own symbol. An impl whose body the side file
could not carry is withheld by name and the dependent keeps its refusal. A reference to
a declaration's parameter crosses as `&param:<pos>` and a reference to a container as
`&<the container's spelling>`, because a carried body's receiver local has that type.

An impl's **method** rows hang off the impl record, so a projection or a vtable reaches
the body through the impl it selected — the same wiring a local `impl` has.

A signature naming a *container* of a shipped type is still withheld, for the same
reason a container of a type-parameter is.

**A type's own symbol crosses with its record.** Nothing links a struct, so the
image never needed its symbol before `TypeId` did. `TypeId::of::<T>()` folds a
number from `T`'s mangled identity, and a *second* crate cannot derive that string:
a def id is this compilation's. So a `struct`/`enum` record now carries the symbol
the dependency's backend emitted, ahead of its variants:

    struct	dep::E	busty_dep-<hash>_<def>

(the first version with this field — an older reader would read the symbol as a
variant record.) The dependent registers it with the def, so both crates spelling
`T`'s identity read one string and fold one number. That is what makes
`dep::e_id() == TypeId::of::<dep::E>()` true across the boundary rather than a
typing coincidence, and it is the row the corpus case and the driver test assert.

**A trait's declaration carries its parameters**, one entry per parameter after
`Self`, in the order written: `-` for one that declares no default and the default's
own `MetaTy` spelling for one that does, joined by `|`. A lifetime is an entry like
any other, because it occupies an argument position. The count is what an `E0107` is
asked about — a dependent that wrote `dep::Into<'de, Error>` against a record with no
parameters was told *"trait takes 0 generic arguments"* — and the first defaulted
position is what says a use may write fewer arguments than the declaration has, which
is `trait IntoDeserializer<'de, E = Error>`. A default the image cannot spell is
written as none, so a use that omits that argument is an `E0107` rather than a
substitution of a type the image invented.

An `impl` of a dependency's trait for a type **in this crate** is registered on its
own terms: the methods and constants it declares are taken as written, because the
image carries the declaration's method names and not the signatures an impl would
have to match. Method membership is not checked against a declaration at all in
this build — a local trait's `impl` may declare a method the trait does not, where
rustc reports `E0407` — and a foreign trait's declared constants are not paired for
the same reason. Both are stated limits, not silent ones.

A public item inside a **private module** is not in the image, and a dependent that
writes the path gets the same `E0603` rustc gives.

A published type is carried only if every type its **public** fields name is
carried too, or if the field is private and its layout is known — which is always,
since the layout is this compiler's own. A public field of a type from another
crate, or of one already left out, makes the whole type unrepresentable, and a
public function whose signature names such a type is withheld with it. The crate's own build warns for each public type or
function it withholds **for that reason**, and the name is in the image as a
`withheld` record so a dependent is told the shape rather than "cannot find".

rustc carries a `pub struct Pub { helper: Helper }` in full even when `Helper`
is private — a private *field* type is not a `private_interfaces` lint — so a
dependent may name `Pub`. This image now does the same, through the layout rather
than the name. Where rustc lints (`pub fn worse() -> Helper`), the dependent gets a
hard "type is private" error; this image withholds the function and answers a
dependent that names one with the shape that withheld it. That divergence is
stated here rather than papered over.

## What a generic item is not

A dependency's **type** crosses with its parameters and instantiates in the
dependent: `Wrap { v: 3u32 }` over `pub struct Wrap<T> { pub v: T }` builds, runs and
prints. A dependency's **function** does not, because what a call needs is not a
signature but a body, and this build has none to give.

The reason is the pipeline, and three measurements pin it:

- The dependency **emits nothing** for a generic item. A library whose only item is
  `pub fn ident<T>(v: T) -> T` archives an **8-byte empty `.rlib`** — `ar t` lists no
  member — while an older image named `fn ident busty_libra_<hash>_189 param:0
  param:0 safe`, a symbol no object holds. The actor is not the writer and not the
  linker: the driver's codegen seed list skips every body whose def declares
  parameters (`!resolution.params(owner).is_empty()`), because there is nothing to
  lower a template *for* until an instantiation names the arguments.
- A generic body is **checked only at an instantiation**, never at its declaration.
  `pub fn bad<T>(v: T) -> T { v + 1 }` compiles here where rustc answers `E0369`, and
  `bad(3u32)` compiles and prints `4`. So there is no checked template body for an
  image to carry; one would have to be built for every generic item of every crate
  first, which is front-end work on every dependency build.
- The instantiation would have to be produced **in the dependent**, as rustc does
  without `-Zshare-generics` — no linking change and no ABI change, since the clone
  def is the dependent's own — and that needs the body to cross with its **callees
  spelled as paths**, because a `DefId` belongs to the dependency's compilation and
  cannot be named in this one.

So the record is withheld by shape (`withheld … generic`) and a call is refused
naming the item, which is the honest answer while no body crosses.

**The name still binds.** A withheld record is refused wherever it is written, and
`use dep::ident;` is a program rustc runs — a crate that re-exports a dependency's
generic function failed to compile for a reason unrelated to anything it does. So a
withheld `generic` name whose module this image carries is bound in the value
namespace, and the *value* is what is refused: a call, a turbofish instantiation, or
the item taken as a function pointer, each naming the item and the crate it came
from. A path whose head is a **type** rather than a module (`Wrap::make`) is left
withheld, because a module created for it would shadow the type in the namespace the
path walk reads — a wrong answer in place of a refusal.

What remains untraded is arity: the image carries no parameter list for a function
it withholds, so a call with the wrong number of arguments is told the item is
generic rather than how many parameters it declares. Carrying the item's name and
arity and refusing at the instantiation is measured in
`handoffs/BUST-900-cross-crate-generic-bodies.md` (captain's drive), together with
the design that would let a body cross.

A diagnostic never quotes the placeholder. `Ty::Param` and `Ty::ParamRef` render as
`{type parameter}` when nothing tells them a name, and that token reached a user's
refusal once — `` a function that returns a reference (`&{type parameter}`) `` for
`fn first<T>(v: &Vec<T>) -> &T`, where rustc spells the type `&T`. The sentence now
reads the name off the declaration, and two checks hold the line from both sides:
`scripts/check_diagnostics.py` refuses a refusal literal that *hard-codes* one, and
`compiler/crates/busty-driver/tests/generic_parameter_is_named.rs` reads the sentence
off the compiler, because a placeholder that arrives through a `format!` slot is
invisible to a source scan.

## What a generic item's body is: the side `.bmeta`

A generic item's body crosses in a **file of its own**, `lib<stem>.bmeta`, written
beside `lib<stem>.rmeta` by the crate that declares the item (`BUSTYBODY7`,
`busty_meta::BODY_MAGIC`). It is not in the image, and the reason is the 10x
peak-memory block: an image is read by **every** dependent that links the crate,
while a body is read only by one that instantiates the template it belongs to.
Bodies in the image would spend a dependent's peak on generic code it never calls;
a side file costs nothing until it is used.

**What the declaring crate does.** After the item pass, and before the source text
and the bodies are freed, every **public generic function** this crate declares is
checked once with its own parameters in place of the arguments (`Ty::Param(pos)`),
borrow-checked, lowered to MIR, and encoded — all in a scratch diagnostic bag. Three
outcomes, and the third is why this is safe to land on a tree that compiles crates:

- the body fits the format's vocabulary, and is carried;
- it does not check, does not borrow-check, or uses a shape the format does not
  spell, and is **withheld by name and reason** in the same file;
- and in both cases the *library* builds exactly as it did before.

The check is the one thing a body needs before it can be carried at all: a template
is checked once per instantiation today and never as a declaration, so a body that
nobody instantiated had no checked form to send. Running it here, on the public
generic surface only, is what makes the file exist; a body that fails it stays a
refusal at the dependent's call, with the same sentence the withheld path gives.

**What the format spells.** `BUSTYBODY7` is a symbolic body: types are the image's
own spellings (`param:<pos>` for one the declaration's parameters fill), places are
local indices, and the statements are one vocabulary:

```
body    <path> <value-parameter count> <return ty>
local   <ty>                      # one per local, parameters first
block   <index>                   # opens a block; blocks are in index order
copy    <to> <from>               # a whole-local assignment
movevec <to> <from>               # a buffer's three words changed hands; the source is left empty
borrow  <to> <from> <place>       # `to = &(*from).field`, the address of a projected place
read    <to> <from> <place>       # `to = (*from).field`, a value read out of one
drop    <from> <place>            # run the place's glue: a `Drop::drop`, its fields', a `Box`'s free
dropvec <from> <place> <cursor>   # a buffer's live elements and its allocation, resumed at <cursor>
release <local> <flag|-|> <from|->  # one local a panic unwinding through this frame releases
const   <to> <value> <ty>         # `to = <constant>`, and the value a `return` carries
unit    <to>                      # `to = ()`: the arm an `if` without an `else` falls through with
call    <to> <path> <tys> <args,...>   # tys: `-` or the type arguments; args are l<local> or i<value>:<ty>
methodcall <to> <self> <ty> <method> <tys> <autoref> <args,...>   # a method of a type
bound   <to> <self> <trait> <method> <self_ty> <autoref> <args,...>
binary  <to> <op> <left> <right>   # an operator; each side is l<local> or i<value>:<ty>
panic   <to> <file>:<line>:<col> <hex message>   # a call that does not return
goto    <bb>                      # the block control continues at
switch  <cond> <then> <else>      # a two-way branch on a local
return  copy <from> | const <value>:<ty> | -   # leaves the frame
unreachable                       # a block no path reaches
withheld <path> <reason>
```

A `<place>` is `-` for a local alone, `d` for one dereference, `f<index>` for one
field, and the two joined by a dot for `(*self).field`. `BUSTYBODY6` adds the
records a body that **ends owning a value** is made of: the three statements a
release is (`drop`, `dropvec`, and the `movevec` that leaves one owner of a
buffer), and one `release` row per local the frame's unwind walk frees. The row
carries the local, the **drop flag** that says the value is still there — a local a
`movevec` emptied on one path is not — and the **cursor** a buffer's release resumes
at when a panicking destructor interrupted it. Both are locals of the body, written
by the body's own `const` records, so a dependent's frame skips a value this crate's
frame already gave away, and resumes a release where this crate's frame stopped.
Before this version a body holding a `String` was withheld with "a body with a drop
flag or a release cursor": the format could say a local was a parameter's and
nothing about a local the frame ends owning.

`BUSTYBODY39` adds the trait's own type arguments to the `bound` and `boundtys`
records as a trailing field (empty in older files). One type can implement a trait
twice with different arguments — `Extend<TokenTree>` and `Extend<TokenStream>` for
`TokenStream` — and the method name alone passed over the choice the declaring
crate made, calling the other impl's body.

`BUSTYBODY5` adds the two records a body that hands a **field** to a call is made
of. A whole-local borrow
that only serves a call is already folded into that call — the record names the
local and the reader forms the borrow — but a borrow of a projected place is not,
because the field is not the receiver itself, and `MetaTy` has no spelling for a
reference to a field. `proc_macro2`'s `TokenStream::extend`, whose body is
`tts.stream.extend(...)` over `&mut (*self).0`, is the shape: it was withheld with
"an rvalue of shape borrow" until this version.

`BUSTYBODY7` widens one **token** and adds no record: an ADT path may carry
`{name}` for a segment the crate does not publish — `{private}::Held`. A body that
dispatches on a struct behind a private module has to name the type it dispatches
on, and a method table is keyed by **identity**, so the layout spelling the
reference already used (`*mut opaque:<size>/<align>`) cannot say it: two distinct
types of one layout would key one table, and a call would silently reach the wrong
method. The braces are the spelling a sealed trait already crosses by — they cannot
appear in an identifier, so the type is publishable and unnameable at once — and the
declaring crate publishes the record the body names (its fields, its methods) or
**withholds the body**, because a record naming a path no image carries fails the
whole side file at every dependent rather than the one body that needed it.
`proc_macro2`'s `TokenStream::extend` is the shape: `self.inner.extend(…)` over
`imp::TokenStream`, a struct in a private module, was withheld with "a call to a
method of `{struct}`, a type this image cannot spell" until this version.

The regex on the token is the format's: a path is alphanumerics, `_`, `:` and
`{}`, and nothing else — so this is a widening of one token and not a new record
kind, and a `BUSTYBODY6` file still reads as one that spells no such path.

A body is **blocks**, each ending in exactly one terminator — `return`, `goto`,
`switch` or `unreachable` — so the `if`/`else` a body contains is carried as the
three blocks it lowers to plus the join both arms jump to. Every jump names a block
of the same body and every `switch` names a local; the reader refuses a file where
either is out of range, because an instantiation that indexed past its own blocks
would crash the compiler over a corrupt side file. A `BUSTYBODY2` file still reads:
it is one block, and its `return` is that block's terminator. A **`BUSTYBODY3`** file
is refused as stale and named as such: its `call` record's third field is an
*argument* list where this version reads a *type-argument* list, so reading it by a
heuristic would misparse every call that has an argument.

`bound` is a call to a method a **declared bound** promised — `fn f<T: A>(x: T)`
calling `x.m()`, where `A::m` is a row in `A`'s declaration and no `impl` in the
declaring crate named a body for it. It is not a call to a function, so there is no
`DefId` to carry: the row is named by the trait's published path and the method's
name, and the type the dispatch is made at is carried as the body's own way of
spelling it (`param:0`). `autoref` is the borrow the declaration's `self` asks for —
`-` for a by-value receiver, `&` and `&mut` for the two borrowed ones — and the
receiver is named by the local it is *read from*, so the borrow temporary the MIR
builds for it is folded into this record and not carried: the image has no spelling
for `&{type parameter}`.

`BUSTYBODY1` carried only `copy` and `return`, so a body whose only statement was a
bound method call was withheld; `BUSTYBODY2` is the first format that carries one.

The trait a bound names is found by walking the bound **and its supertraits**
against the declared-method table, never the `dyn` table's flattening: that walk
drops a method taken by value, which is the shape `zmij`'s `F: Float` /
`Sealed::is_nonfinite(self)` is written in. Two traits in the closure declaring one
name is rustc's `E0034` and abstains rather than choosing — `X: Pub` where
`Pub: Base` and both declare `v` is refused by rustc, so it is not answered here.

`panic` is a statement that ends the process instead of returning: the library's
message, byte for byte in hex, and the place its own driver resolved for the
statement. The place cannot be reconstructed here — it is a fact about the library's
source — so it crosses with the body, and a frame a dependent prints names the line
the library wrote rather than a null pointer.

Everything else — a unary operator, a field or an index, a borrow that is not a
bound call's receiver, a drop, a closure, a call to an item that is not a declared
bound's method — is **withheld**, never dropped: a body that lost a
statement would compile a shorter function than the library wrote and a program
built from it would print something rustc does not. Two caps keep the worst case
stated rather than open-ended: 64 KiB of encoded body per item and 4096 items per
crate, both refused **by name** above the bound. The per-item cap is reachable and
measured: a whole-local move costs ≈30 encoded bytes, so it sits at ≈2,335 locals —
a dependent over `pub fn big<T>(v: T) -> T` with 2,320 chained `let`s carried a
65,113-byte body and printed rustc's `7`, and the same function with 2,340 locals was
withheld with `its encoded body is 65704 bytes, above this build's 65536 byte cap`.

**A trait in a private module.** A `sealed` trait is dispatched through and must not be
nameable, so the writer files its impls and methods under the trait's **real module
chain with every private segment written `{name}`** — `zmij`'s `private::Sealed` is
`{private}::Sealed`. Braces cannot appear in a Rust identifier, so no source can spell
that path: `impl dep::{private}::Sealed for T` is a lexer error, `dep::private::Sealed`
stays `E0603`, and the dependent can still *run* the impl because `extern_trait_def`
resolves the braced path to a def filed for dispatch only (`ensure_dispatch_trait`, a
`TraitDef` with no methods — the `trait-method` rows carry the signatures a call
needs). The rule is the one `sealed` exists for: **publishable and unnameable at once**,
and the three guards are tested in `crates/busty-driver/tests/sealed_trait_dispatch.rs`
— the call runs, the trait cannot be imported, the trait cannot be implemented.

**What a bound call runs.** At the instantiation the substituted dispatch type is a
concrete one, so the row answers to exactly one impl: the reader asks
`Resolution::impl_method_in` for `<that type as trait>::name` and the MIR call becomes
a plain `Callee::Func` to the implementing crate's own function, whose symbol crosses
in its object. Three shapes are refused **by name** rather than compiled from half a
body: an impl method that declares parameters of its own, a method whose body the
*declaration* provides (`impl A for u8 {}` with a default `fn m`, which would need the
declaration's body carried too), and a dispatch type the image cannot spell — an
associated type above all, since `ty_to_meta` answers `None` for `Ty::Assoc`.

**What the dependent does.** Registration reads **no body**: the image's `fn` record
with its parameter list is enough to bind the name, and where the crate's side file
is — a path — is all that is kept. The file is opened the first time an
*instantiation* needs it, once per dependency however many of its items are called,
and its body's types are resolved against the parameter list the signature is
registered under. The instance's arguments are substituted into the locals and the
return type (`Resolution::subst_ty`), the statements are copied as they were carried,
and the object is emitted under **this crate's** symbol — the clone def is the
dependent's own, so nothing about linking or the ABI changes. The checker and the
borrow checker are not re-run: the declaring crate ran both, and the dependent is
substituting into a body it cannot see the source of. A dependent that calls no
generic item of a dependency therefore never opens that dependency's body file, and
`tests/carried_body.rs` proves it with the instrument that settles it — the file
replaced by garbage, and the dependent that calls nothing still compiles.

**One rule the format cannot express, and refuses instead.** There is no release in
this vocabulary, so a carried body may only leave a value behind if that value owns
no storage. One local is exempt — the one every `return` leaves the frame with —
because the caller takes that value; a body whose returns disagree leaves a first
arm's value behind on the second path, so for it no local is exempt and the
instantiation is refused. An instantiation at an argument type that *does* own — `dep::keep(…)` at
`String` over `pub fn keep<T>(v: T)` — is refused at the instantiation
(`BUSTY002`, naming the item), where the concrete type is known. The alternative is a
frame that leaks the library's buffer, which is a wrong answer where rustc runs.

**What is measured by it.** `compiler/crates/busty-driver/tests/carried_body.rs`
builds a dependency the way cargo does and asserts, in five programs: a call prints
what rustc prints (`3 7` and `hello`); a body the format cannot spell is refused by
name; an instantiation that would leak is refused; the same item at an inert type
runs; the side file is opened only when an instantiation needs it; and the file
carries what the image withholds. `quote`'s
`TokenStream::extend` — a `match` whose arms delegate to another generic `extend`
through an adapter closure — is *not* reachable by this rung, and the reason is
recorded in the handoff named below.

## The rlib

`--emit=link` on a library writes an `ar` archive of the crate's objects, which is
what an `.rlib` is, and `--print file-names` already named it. The dependent's
link step passes every non-proc-macro `--extern` artifact to `cc` after the
objects, so the linker resolves the dependency's symbols out of its archive. A
proc-macro dylib is not linked in: the compiler loads it to expand.

The archiver is `$AR` when set, else `ar` from `PATH`, the same seam `cc` uses.

## Build scripts

Cargo compiles `build.rs` with whatever `RUSTC` names, runs it, and turns its
`cargo:` lines into `--cfg`, environment variables and search paths for the crate.
Two things were missing on the compiler side:

- `env!` and `concat!` are folded to string literals at expansion, which is how
  `cargo:rustc-env=K=V` reaches the crate (`env!("K")`) and how `OUT_DIR` is
  spelled (`concat!(env!("OUT_DIR"), "/gen.rs")`).
- `std::env::var(name) -> Result<String, VarError>` is rustc's own signature:
  the value is copied out of the process environment, and a name that is not set
  is `Err(VarError::NotPresent)`. `VarError` is rustc's enum with its `Display`,
  `Debug`, `PartialEq` and `Clone`. One divergence, and it is unreachable through
  `var`: this build's `OsString` always holds UTF-8, so `var` never answers
  `NotUnicode`, and because a payload cannot be read through a `&` here, the four
  impls render that variant's payload as `..` rather than printing it. A script
  that constructs `VarError::NotUnicode` by hand sees that; one that calls `var`
  cannot. `std::env::var_os(name) -> Option<OsString>` is rustc's signature too —
  the one a script reads a path out of — and it needs nothing from rustc that this
  build lacks.

`option_env!` is refused by name: the prelude has no `Option` at a compile-time
fold, and nothing in the current subset needs it.

## `--test`

`--test` turns on `cfg(test)`, appends a generated harness that calls every
`#[test]` in the tree, and makes that harness the entry point — the crate root's
own `main` stays an ordinary function, as it does under rustc. The harness prints
libtest's lines:

```
running 3 tests
test adds ... ok
test doubles ... ok
test compares ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Each test is reached through `pub` wrappers inserted in its own module and its
ancestors, because a `#[test] fn` is private and the generated `main` lives in the
crate root.

This is a harness, not libtest. Stated limits, each a shape a crate can write:

- A failing assertion ends the process through the panic path (exit 101), so no
  later test runs.
- `#[ignore]` is honoured: the test is reported as `ignored` and not run.
- `#[should_panic]` is not: a panic unwinds to the top and ends the process, and
  there is no `catch_unwind` for the harness to hold one, so such a test fails.
- A filter argument on the command line is ignored, and there is no `--list`.
- The crate root's `main` stays an ordinary function and only the entry point is
  replaced, as rustc does: a test may call `main()`. The harness itself is a
  `fn __busty_test_main()` that registration makes the entry point.

The doc-test stage is rustdoc's, and rustdoc is rustc: it decodes a dependency's
`.rmeta` with rustc's own encoder, so on this compiler's image it stops with
`E0786 invalid metadata files for crate`. That is the one stage of `cargo test` that
reads metadata with the toolchain — `cargo test --lib`, the unit-test stage, needs
no shim at all.

The doc-test stage is served instead of shimmed away: `bustc` is itself the
`RUSTDOC` that runs it, so one binary is both stages and a doc test sees exactly
what a dependent crate sees — each snippet is compiled and run by the compiler that
built the crate, against this compiler's images. It reports rustdoc's
line-per-snippet shape and exits non-zero when a snippet fails. It has no HTML
renderer, so an invocation that is not `--test` (`cargo doc`) is refused by name
instead of answered with nothing: a documentation build that wrote no page and
exited 0 would be the silent pass this stage exists to remove.

An invocation is rustdoc's when its program name contains `rustdoc`, or its line
carries a flag rustc does not have (`--test-run-directory`, `--persist-doctests`,
`--crate-version`, the `--markdown-*`/`--html-*` set). `--test` alone is not
enough: that is rustc's own harness build, and `bustc --test src/lib.rs` still
builds and runs the crate's unit tests.

Both spellings of a document are read — `///` and `//!` line comments, and `/** */`
and `/*! */` block comments with rustdoc's `*` gutter stripped — because a fence the
stage cannot see is one it would report `ok` about over an empty set. Rows carry
rustdoc's own line numbers (a block comment numbers its lines one lower than their
physical line, measured on three shapes) and its `- compile` / `- compile fail`
suffixes. A snippet is wrapped in `fn main` unless it declares one, and the search
skips comments and string literals, so prose that mentions `fn main` does not lose
the wrapper. A flag on the line that the stage does not understand — `--cfg`, a lint
level — is refused with exit 2 and no verdict rather than silently dropped.

Its fence words are rustdoc 1.99's own, measured word by word rather than assumed:

- The language word is `rust`, case-sensitive; a bare fence is Rust. The *first*
  word decides a fence that does not name `rust`, exactly as rustdoc decides it —
  a Rust attribute there (`no_run`, `ignore`, `compile_fail`, `should_panic`,
  `test_harness`, `ignore-<target>`) makes the fence Rust, an edition makes it
  Rust when every word is known, and anything else (`text`, `sh`, `toml`, `Rust`,
  `playground`, a typo in the language slot) is a foreign-language marker, so the
  fence is skipped as rustdoc skips it.
- A word rustdoc does not know, on a fence that *is* Rust, is ignored and reported
  as a warning on stderr; the snippet still runs and its verdict still counts. That
  is rustdoc's behaviour (`rust,not_an_attribute` runs there), and it is the reason
  `compile_fail,E0308` is not a test that disappears.
- `ignore-<target>` ignores only when the host triple contains `<target>`, which
  is rustdoc's rule: `ignore-linux` and `ignore-gnu` ignore here, and
  `ignore-aarch64-apple-darwin` still runs. `only-<target>` is a no-op to rustdoc
  1.99 and is a no-op here. `playground` and `noplayground` are HTML-only.
- `should_panic(expected = "..")` is accepted and the message is not checked, and a
  `compile_fail` code is accepted and not checked: rustdoc checks neither.
  `test_harness` builds the snippet with `--test`, and `standalone_crate` is what
  every snippet here already is.

Where this stage can still disagree with rustdoc, stated because the numbers are
not claimed to be equal in general: a snippet is compiled by this compiler, so one
it refuses fails here and passes under rustdoc; and a `test_harness` snippet runs
under this compiler's harness, not libtest. On the fixture
`scripts/cargo_plumbing.py` uses — one fence per accepted and skipped word above —
the counts and verdicts are compared against the toolchain's own `rustdoc --test`
on the same file, and must match.

A doc-test line with no crate root has nothing to read, so it stops with exit 2 and
reports no verdict rather than a `test result: ok` about no file. Nothing else
needs naming: the stage's compiler is the binary it is running in, so a doc test
cannot be staged by a compiler that did not build the crate.

Either name both variables per command, or put both lines in the crate's
`.cargo/config.toml` and `cargo build`, `cargo test` and `cargo run` all speak this
compiler:

```console
$ RUSTC=compiler/target/release/bustc RUSTDOC=compiler/target/release/bustc cargo test
```

```toml
[build]
rustc = "/path/to/compiler/target/release/bustc"
rustdoc = "/path/to/compiler/target/release/bustc"
```

A configured workspace then needs no environment at all.

`BUSTYMETA37` records whether each type parameter of a generic function is a
const parameter, so a dependent's `plain::<true>()` supplies a value rather than
a type.

`BUSTYMETA36` spells a constant type argument as `const:<value>`, so a
const-generic application such as `HasIterator<false>` crosses with its argument
rather than as the bare template.
