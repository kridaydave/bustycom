//! Diagnostics: rustc-shaped codes and levels, rendered text, and the JSON
//! stream `cargo` parses.
//!
//! Two rules from the crew apply to this crate directly. A diagnostic carries a
//! machine-readable `code.code` (the `E0119` a build system classifies on), never
//! a phrase a classifier has to sniff out of prose. And a check this compiler
//! does not implement yet is published as an **error with a code**, never as a
//! silent acceptance: a missing check that compiles is a miscompile, not a gap.

use std::fmt::Write as _;
use std::io::{self, Write};

use busty_span::{Footprint, Span};

/// How loud a diagnostic is. The order is rustc's.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Error,
    Warning,
    Note,
    Help,
    FailureNote,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warning => "warning",
            Level::Note => "note",
            Level::Help => "help",
            Level::FailureNote => "failure-note",
        }
    }
}

/// An error code: `E0119` for a check rustc owns, `BUSTY0xx` for a check this
/// compiler defers. Both are errors; the prefix is how a reader tells which.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Code(pub &'static str);

/// How loudly a lint is reported. The order is rustc's: a cap lowers a level and
/// never raises it, and nothing lowers `Forbid`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LintLevel {
    /// Nothing at all.
    Allow,
    /// A diagnostic that does not stop the build: the program is built as if the
    /// lint were off.
    Warn,
    /// A diagnostic that stops the build, rustc's default for these lints.
    Deny,
    /// A diagnostic that stops the build and cannot be lowered again.
    Forbid,
}

/// The lint levels this compiler honours, by rustc's names for the three lints
/// its constant folder stands in for: `arithmetic_overflow` (an operation that
/// does not fit), `overflowing_literals` (a literal that does not), and
/// `unconditional_panic` (a division or remainder by a constant zero, and
/// `MIN / -1`). `-A`, `-W`, `-D`, `-F` and `--cap-lints` set them; a name this
/// build does not emit is accepted and ignored, which is what rustc does with
/// `-A unused` on a crate that has nothing to warn about.
#[derive(Clone, Copy, Debug)]
pub struct Lints {
    pub arithmetic_overflow: LintLevel,
    pub overflowing_literals: LintLevel,
    pub unconditional_panic: LintLevel,
    /// Which lints a `--force-warn` set: rustc's forced warnings survive a
    /// `--cap-lints`, so the cap leaves them alone.
    pub forced: [bool; 3],
}

impl Default for Lints {
    fn default() -> Self {
        Lints {
            arithmetic_overflow: LintLevel::Deny,
            overflowing_literals: LintLevel::Deny,
            unconditional_panic: LintLevel::Deny,
            forced: [false; 3],
        }
    }
}

impl Lints {
    /// Apply one level to every lint this build emits, which is what `--cap-lints`
    /// and a name-less `-A`/`-W`/`-D`/`-F` mean. A lint set to `Forbid` stays.
    pub fn set_all(&mut self, level: LintLevel) {
        for slot in [&mut self.arithmetic_overflow, &mut self.overflowing_literals, &mut self.unconditional_panic] {
            if *slot != LintLevel::Forbid {
                *slot = level;
            }
        }
    }

    /// Lower every lint to at most `cap`, which is what `--cap-lints` means: it is
    /// applied after the other flags, never in the order it appears on the command
    /// line, it cannot raise a level, and it lowers a `-F` as well — rustc builds
    /// `-F arithmetic_overflow --cap-lints allow`. Only a forced warning is out of
    /// its reach.
    pub fn cap(&mut self, cap: LintLevel) {
        let slots = [&mut self.arithmetic_overflow, &mut self.overflowing_literals, &mut self.unconditional_panic];
        for (index, slot) in slots.into_iter().enumerate() {
            if !self.forced[index] {
                *slot = std::cmp::min(*slot, cap);
            }
        }
    }

    /// `--force-warn <name>`: a warning that a later `--cap-lints` cannot lower.
    pub fn force_warn(&mut self, name: &str) -> bool {
        let index = match name {
            "arithmetic_overflow" => 0,
            "overflowing_literals" => 1,
            "unconditional_panic" => 2,
            _ => return false,
        };
        self.forced[index] = true;
        let slot = match index {
            0 => &mut self.arithmetic_overflow,
            1 => &mut self.overflowing_literals,
            _ => &mut self.unconditional_panic,
        };
        if *slot != LintLevel::Forbid {
            *slot = LintLevel::Warn;
        }
        true
    }

    /// `true` if `name` is a lint this build emits. The caller ignores the answer:
    /// a level for a name this build does not emit has nothing to apply to. rustc
    /// additionally reports `unknown lint` (`E0602`) for such a name, which this
    /// build does not, because cargo passes `--force-warn=unused_crate_dependencies`
    /// with no dependency checking behind it; the divergence is named in
    /// `docs/busty-compiler-architecture.md`.
    pub fn set(&mut self, name: &str, level: LintLevel) -> bool {
        let index = match name {
            "arithmetic_overflow" => 0,
            "overflowing_literals" => 1,
            "unconditional_panic" => 2,
            _ => return false,
        };
        // `-F` cannot be lowered by a later `-A`/`-W`/`-D` (only by the cap, which
        // is applied after every flag), and a `--force-warn` level is not changed by
        // *any* later level or by the cap: `--force-warn arithmetic_overflow -D
        // arithmetic_overflow` warns and builds under rustc, as do `-A` and `-F`
        // after it.
        if self.forced[index] {
            return true;
        }
        let slot = match index {
            0 => &mut self.arithmetic_overflow,
            1 => &mut self.overflowing_literals,
            _ => &mut self.unconditional_panic,
        };
        if *slot != LintLevel::Forbid {
            *slot = level;
        }
        true
    }
}

impl Code {
    pub const CONFLICTING_IMPL: Code = Code("E0119");
    /// A `main` whose return type is not `()`: rustc reports this against
    /// `Termination`, which is the trait this compiler does not have.
    pub const INVALID_MAIN_RETURN: Code = Code("E0277");
    pub const TYPE_MISMATCH: Code = Code("E0308");
    /// A `let` given a name that is already bound in the same pattern space, and
    /// any other second definition of one name in a crate.
    pub const DUPLICATE_DEFINITION: Code = Code("E0428");
    /// A call with the wrong number of arguments.
    pub const WRONG_ARG_COUNT: Code = Code("E0061");
    /// A closure with the wrong number of parameters for the signature it is
    /// handed to: `map(|x, y| …)` where `map` calls it with one item. rustc's
    /// E0593, and its words.
    pub const CLOSURE_WRONG_PARAMS: Code = Code("E0593");
    /// `return;` in a function whose return type is not `()`.
    pub const RETURN_STATEMENT_WITHOUT_VALUE: Code = Code("E0069");
    /// An assignment to a binding that was not declared `mut`.
    pub const ASSIGN_TO_IMMUTABLE: Code = Code("E0384");
    /// An operation rustc requires an `unsafe` block for: a raw-pointer read or
    /// write, an access to a union field, or a call to one of the `unsafe`
    /// methods this build has.
    pub const UNSAFE_OP: Code = Code("E0133");
    /// A union field whose type is not `Copy` and is not wrapped in
    /// `ManuallyDrop`: rustc's "field must implement `Copy` or be wrapped in
    /// `ManuallyDrop<...>` to be used in a union".
    pub const UNION_FIELD_NOT_COPY: Code = Code("E0740");
    /// A union expression that initialises no field or more than one: rustc's
    /// "union expressions should have exactly one field".
    pub const UNION_FIELD_COUNT: Code = Code("E0784");
    /// A `*x` on a type that is not an address, and an `as` between types that
    /// have no conversion.
    pub const INVALID_DEREF: Code = Code("E0614");
    pub const INVALID_CAST: Code = Code("E0605");
    /// A cast from a reference to a number, which rustc asks to be written
    /// through a raw pointer first (`&v as *const T as usize`).
    pub const CAST_REF_TO_INT: Code = Code("E0606");
    /// `break`/`continue` with no enclosing loop.
    pub const BREAK_OUTSIDE_LOOP: Code = Code("E0268");
    /// An `if` with no `else` where the `then` arm's type is not `()`.
    pub const IF_MISSING_ELSE: Code = Code("E0317");
    /// A binary operator applied to operand types it does not have.
    pub const BAD_OPERATOR_OPERAND: Code = Code("E0277");
    /// A unary operator applied to a type it does not have.
    pub const BAD_UNARY_OPERAND: Code = Code("E0600");
    /// `*x` where `x` has no target: rustc's own code, and its own words.
    pub const CANNOT_DEREF: Code = Code("E0614");
    /// A name that resolves to nothing.
    pub const NAME_NOT_FOUND: Code = Code("E0425");
    /// A constant the compiler had to evaluate and could not: rustc's `E0080`,
    /// which is what an immediate outside its range is.
    pub const CONST_EVAL_FAILED: Code = Code("E0080");
    /// A constant that is not one: rustc's `E0435`, which is what a runtime value
    /// in a const position is.
    pub const NOT_A_CONSTANT: Code = Code("E0435");
    /// A parameter list that binds one name twice.
    pub const DUPLICATE_PARAMETER: Code = Code("E0415");
    /// A call of something that is not a function: a local shadowing a function
    /// name is a value in call position, which rustc refuses.
    pub const NOT_CALLABLE: Code = Code("E0618");

    /// A closure whose call trait is weaker than the bound asks for: rustc's own
    /// code for it, distinct from the general `E0277`.
    pub const CLOSURE_KIND_MISMATCH: Code = Code("E0525");

    /// `#[derive(Copy)]` on a type one of whose fields is not `Copy`: rustc's own
    /// code for the marker's only obligation.
    pub const COPY_NOT_IMPLEMENTED: Code = Code("E0204");
    /// `#[derive(Default)]` on an enum with no `#[default]` variant: rustc's own
    /// code for a derive that needs to be told which variant is the empty one.
    pub const NO_DEFAULT_VARIANT: Code = Code("E0665");
    /// A `#[default]` written where rustc's derive cannot read it: on a variant
    /// that is not a unit variant, or on two variants of one enum. rustc reports
    /// both with no code at all, so this build carries one here for the same
    /// reason [`UNCODED`] exists — a build system classifies on the
    /// code, and the sentence is rustc's.
    pub const DEFAULT_VARIANT_MISPLACED: Code = Code("BUSTY006");
    /// A call through a closure value with the wrong number of arguments. A named
    /// function's arity error is `E0061`; a closure's is this one.
    pub const CLOSURE_WRONG_ARG_COUNT: Code = Code("E0057");
    /// An arithmetic operator whose two sides agree on a type it has no meaning
    /// for (`true + 1`). rustc's operator-trait code, separate from `E0308`,
    /// where the two sides do not agree on a type at all.
    pub const ARITHMETIC_ON_TYPE: Code = Code("E0369");
    /// rustc's "binary assignment operation `+=` cannot be applied to type `M`":
    /// a compound assignment needs the compound trait, not the plain one.
    pub const BINARY_ASSIGN_ON_TYPE: Code = Code("E0368");
    pub const MAIN_WRONG_TYPE: Code = Code("E0580");
    pub const MAIN_NOT_FOUND: Code = Code("E0601");
    /// A type name that no item declares. rustc reports it under `E0425` — the
    /// same code as an unresolved value — since the type and value namespaces
    /// share one resolution error in the compiler's own JSON. A name that *is*
    /// declared, but only as a value, is [`EXPECTED_TYPE_FOUND_VALUE`] instead:
    /// rustc tells a name in the wrong namespace apart from a name that is not
    /// there at all.
    pub const TYPE_NOT_FOUND: Code = Code("E0425");
    /// A value — a constant, a static, a function — written where a type is
    /// expected. rustc's "cannot find type `C` in this scope", with a note that
    /// a constant named `C` exists in another namespace; this build carries one
    /// message line, so the note is not a separate field.
    pub const EXPECTED_TYPE_FOUND_VALUE: Code = Code("E0573");
    /// A struct or enum that contains itself with no indirection, so it has no
    /// finite size.
    pub const RECURSIVE_TYPE: Code = Code("E0072");
    /// `#[repr(transparent)]` on a shape whose layout no single field can stand
    /// for: rustc's rule, in rustc's words — "transparent struct needs at most one
    /// non-trivial field". A promise about a layout this build cannot read is
    /// refused rather than approximated.
    pub const TRANSPARENT_NEEDS_ONE_FIELD: Code = Code("E0690");
    /// `#[repr(transparent)]` beside another `repr` hint, which rustc refuses
    /// because the other hint is a promise about the same layout that transparency
    /// has already fixed.
    pub const TRANSPARENT_WITH_OTHER_REPR: Code = Code("E0692");
    /// A type alias whose definition names itself (directly or through another
    /// alias), so expanding it never reaches a concrete type.
    pub const RECURSIVE_ALIAS: Code = Code("E0391");
    /// A struct literal that omits a field.
    pub const MISSING_FIELD: Code = Code("E0063");
    /// A struct literal that names a field the type does not have.
    pub const NO_SUCH_FIELD: Code = Code("E0560");
    /// A struct literal that initialises one field twice.
    pub const DUPLICATE_FIELD: Code = Code("E0062");
    /// A field access on a type that has no such field.
    pub const NO_FIELD: Code = Code("E0609");
    /// A method call naming a method the self type does not have.
    pub const NO_METHOD: Code = Code("E0599");
    /// A `match` whose patterns do not cover every value.
    pub const NON_EXHAUSTIVE_MATCH: Code = Code("E0004");
    /// A slice pattern that names more elements than the array it matches.
    pub const PATTERN_SLICE_LENGTH: Code = Code("E0527");
    /// A slice pattern with a rest that names more elements than the array has,
    /// which rustc states as "requires at least" rather than "requires".
    pub const PATTERN_SLICE_AT_LEAST: Code = Code("E0528");
    /// A slice pattern against a value that is neither an array nor a slice.
    pub const PATTERN_NOT_A_SLICE: Code = Code("E0529");
    /// One name bound twice in a single pattern, so the second binding would
    /// quietly win: rustc's "identifier is bound more than once".
    pub const PATTERN_BOUND_TWICE: Code = Code("E0416");
    /// An or-pattern whose alternatives do not all bind the same names, so the
    /// arm's body reads a binding one of the paths never assigned.
    pub const PATTERN_BINDING_NOT_IN_ALL: Code = Code("E0408");
    /// A `let` whose pattern does not cover every value and which has no `else`
    /// clause: rustc's "refutable pattern in local binding".
    pub const REFUTABLE_LET: Code = Code("E0005");
    /// A method or associated function defined twice for one type. rustc reports
    /// an inherent duplicate under `E0592` (`E0201` is the trait-impl case).
    pub const DUPLICATE_METHOD: Code = Code("E0592");
    /// A trait a bound or an `impl` names, which this crate does not declare.
    pub const TRAIT_NOT_FOUND: Code = Code("E0405");
    /// An applied type whose argument count is not the declaration's.
    pub const GENERIC_ARGS: Code = Code("E0107");
    /// `Self` written where there is no impl or trait to resolve it against.
    pub const SELF_OUTSIDE_IMPL: Code = Code("E0411");
    /// An `impl` that does not provide every item its trait declares.
    pub const MISSING_TRAIT_ITEM: Code = Code("E0046");
    /// An `impl` of an auto trait (`Send`, `Sync`) written without `unsafe`:
    /// rustc's E0200, "the trait `Send` requires an `unsafe impl` declaration".
    pub const AUTO_TRAIT_UNSAFE: Code = Code("E0200");
    /// An `unsafe impl` of a trait that is not an auto trait: rustc's E0199,
    /// "implementing the trait `Clone` is not unsafe".
    pub const IMPL_NOT_UNSAFE: Code = Code("E0199");
    /// An `impl` that writes a method its trait does not declare.
    pub const METHOD_NOT_MEMBER: Code = Code("E0407");
    /// A method whose parameter list is not the trait's, by count: rustc's
    /// "method `a` has 2 parameters but the declaration in trait `T::a` has 1".
    pub const METHOD_PARAM_COUNT: Code = Code("E0050");
    /// An `impl` that binds a `type` item its trait does not declare.
    pub const ASSOC_TYPE_NOT_MEMBER: Code = Code("E0437");
    /// An `impl` that defines a `const` item its trait does not declare.
    pub const CONST_NOT_MEMBER: Code = Code("E0438");
    /// An `impl`'s associated constant whose declared type is not the trait's.
    pub const IMPLEMENTED_CONST_TYPE: Code = Code("E0326");
    /// An operator impl's method whose return type is not the `Output` it bound.
    pub const IMPLEMENTED_METHOD_TYPE: Code = Code("E0053");
    /// One associated constant declared twice in one `impl` block.
    pub const DUPLICATE_ASSOC_CONST: Code = Code("E0201");
    /// Two members of one `impl` block sharing a name across item kinds — `type A`
    /// beside `fn A`, or a `const` beside a `type`. rustc's E0201, the code its
    /// duplicate-definitions family carries.
    pub const DUPLICATE_MEMBER: Code = Code("E0201");
    /// A `Self::A` or `T::A` naming an associated type that no trait in the self
    /// type's bounds declares.
    pub const ASSOC_TYPE_NOT_FOUND: Code = Code("E0220");
    /// A `Self::A`/`T::A` where more than one trait of the self type's bounds
    /// declares `A`, so the name does not decide which one is meant.
    pub const ASSOC_TYPE_AMBIGUOUS: Code = Code("E0221");
    /// The compiler could not carry out an operation on the machine it was asked
    /// to do it on: an output directory or file could not be created or written, a
    /// module, `include!` or `--extern` file could not be read for a reason that is
    /// not about the program, a linker, an assembler or the proc-macro host could
    /// not be started or run, or a dependency's image was written by another build.
    ///
    /// Neither of the codes it sits beside would be true. `BUSTY002` says the
    /// construct is unimplemented, and a build system reads that as "stop asking
    /// this compiler" — it would rewrite the crate over a full disk or a missing
    /// `cc`. `BUSTY001` is a defect in this compiler, and a host with no linker is
    /// not a bug to file here. A host failure is a fourth actor: the machine. The
    /// run carries no verdict about the program, so it exits 2 (see
    /// [`crate::`]'s `Status::Unusable`) rather than 1, and the answer to it is to
    /// fix the host and retry, not to change the crate.
    ///
    /// `BUSTY006` was this code's first number, and a landing on master had
    /// already given that number to `DEFAULT_VARIANT_MISPLACED` — two consts with
    /// one string compile and print the same code for two different actors, which
    /// the `every_busty_code_is_distinct` test below now refuses.
    pub const HOST_FAILURE: Code = Code("BUSTY007");
    /// An instantiation chain that never ends: a generic that asks for a new
    /// instantiation of itself at every step. rustc reports the same condition
    /// uncoded ("reached the recursion limit while instantiating"); a build system
    /// classifies on a code, so this build has one.
    pub const INSTANTIATION_LIMIT: Code = Code("BUSTY005");
    /// A bare type name that names more than one impl, with nothing in the call to
    /// pick between them: rustc's E0283, "type annotations needed".
    pub const AMBIGUOUS_SELF_TYPE: Code = Code("E0283");
    /// More than one method or associated item applies to a bare type name, so the
    /// call names no single one: rustc's E0034.
    pub const MULTIPLE_APPLICABLE: Code = Code("E0034");
    /// A generic argument nothing determines.
    pub const TYPE_ANNOTATION_NEEDED: Code = Code("E0282");
    /// A type that must be known at one point and nothing settles: rustc's
    /// E0284, which is what `"12".parse()` with no expectation answers.
    pub const TYPE_MUST_BE_KNOWN: Code = Code("E0284");
    /// A trait bound a call site does not satisfy. rustc's code, and the one a
    /// bound is checked under at the instantiation that needs it.
    pub const TRAIT_NOT_IMPLEMENTED: Code = Code("E0277");
    /// A bound that re-asks itself and never becomes smaller, so nothing settles
    /// it: rustc's E0275, "overflow evaluating the requirement". Distinct from
    /// E0277 because the program is not simply missing an impl — `impl<T: Copy +
    /// Show> Show for T` asks its own parameter for the obligation it is
    /// answering, and rustc names that cycle rather than reporting the bound
    /// unsatisfied.
    pub const TRAIT_OVERFLOW: Code = Code("E0275");
    /// A `Self` whose size is unknown where rustc demands one: rustc's E0277,
    /// "the size for values of type `Self` cannot be known at compilation time".
    /// A `Self` inside an applied type reaches this rather than E0038, because
    /// what fails is the type parameter's implicit `Sized` bound, not object
    /// safety.
    pub const SIZED_REQUIRED: Code = Code("E0277");
    /// An associated-type binding a bound asks for that the instantiation does not
    /// have: rustc's E0271, "type mismatch resolving `<X as Trait>::Item == T`".
    pub const ASSOC_TYPE_MISMATCH: Code = Code("E0271");
    /// A trait that cannot become a trait object: rustc's E0038, "the trait
    /// `X` cannot be made into an object". This build's table holds methods and
    /// nothing else, so every rule it enforces is rustc's own or narrower.
    pub const OBJECT_UNSAFE: Code = Code("E0038");
    /// `dyn A + B` with a trait beside the object's own: rustc's E0225, "only
    /// auto traits can be used as additional traits in a trait object".
    pub const NON_AUTO_TRAIT_BOUND: Code = Code("E0225");
    /// A move of a value whose size is not known: calling a by-value method
    /// through a trait object, where rustc's E0161 is "cannot move a value of
    /// type `dyn X`: the size ... cannot be statically determined".
    pub const DYNAMIC_SIZE_MOVE: Code = Code("E0161");
    /// An assignment to a place that is not mutable: a field of a frozen binding,
    /// or a write through a shared reference.
    pub const ASSIGN_TO_FROZEN: Code = Code("E0594");
    /// A `&mut` borrow of a binding that was not declared `mut`, including a
    /// `&mut self` receiver. rustc's E0596 is "cannot borrow as mutable"; a write
    /// through a `&` reference is the assignment code above.
    pub const BORROW_AS_MUTABLE: Code = Code("E0596");
    /// A write to a value a live borrow is reading: rustc's E0502, "cannot borrow
    /// as mutable because it is also borrowed as immutable". This build has no
    /// borrow checker, so the one shape it knows is the one it emits code for that
    /// cannot survive: a vector written while a slice of its buffer is being read.
    pub const BORROW_CONFLICT: Code = Code("E0502");
    /// A value used after it was moved into something else.
    pub const USE_OF_MOVED: Code = Code("E0382");
    /// A binding read before any assignment could have put a value in it: the
    /// definite-assignment rule a `let x;` has to keep.
    pub const USE_OF_UNINITIALIZED: Code = Code("E0381");
    /// A `let x;` that no assignment ever gives a type to, and the shapes this
    /// build cannot infer a type for from the use alone.
    pub const TYPE_ANNOTATIONS_NEEDED: Code = Code("E0282");
    /// A by-value use of something reached through a reference.
    pub const MOVE_OUT_OF_REF: Code = Code("E0507");
    /// A field moved out of a type that implements `Drop`: rustc refuses it
    /// because the destructor would run on a value with a hole in it.
    pub const MOVE_OUT_OF_DROP: Code = Code("E0509");
    /// A value moved while a borrow of the place that holds it is live: the
    /// borrow promises the storage stays where it is, and a move empties it.
    pub const MOVE_WHILE_BORROWED: Code = Code("E0505");
    /// An element moved out of an array: rustc's `E0508`, "cannot move out of
    /// type `[T; N]`, a non-copy array" — an array is not indexed into by value,
    /// so the element is copied by an index read and the array still owns it.
    pub const MOVE_OUT_OF_ARRAY: Code = Code("E0508");
    /// The left side of an `=` that is not an assignable place.
    pub const NOT_ASSIGNABLE: Code = Code("E0070");
    /// A struct field of reference type with no lifetime parameter.
    pub const MISSING_LIFETIME: Code = Code("E0106");
    /// A returned borrow of a place the function owns — a local, or a temporary
    /// it built — which is gone when the caller reads it: rustc's E0515, "cannot
    /// return value referencing local variable".
    pub const RETURNS_A_BORROW_OF_A_LOCAL: Code = Code("E0515");
    /// A call to a function that is not `const` where a constant is required:
    /// rustc's E0015, "cannot call non-const function in constants".
    pub const CONST_CALL_NOT_CONST: Code = Code("E0015");
    /// A constant written where a type parameter belongs: rustc's E0747,
    /// "constant provided when a type was expected".
    pub const CONSTANT_FOR_A_TYPE: Code = Code("E0747");
    /// A `cfg`/`cfg!` predicate rustc reads as malformed rather than as a name it
    /// does not know: rustc's E0539, "malformed cfg input".
    pub const MALFORMED_CFG: Code = Code("E0539");
    /// One field name declared twice in a struct or a variant.
    pub const DUPLICATE_FIELD_DECL: Code = Code("E0124");
    /// A pattern that gives the wrong number of fields for the variant it names.
    pub const PATTERN_FIELD_COUNT: Code = Code("E0023");
    /// A struct pattern that names a field the shape does not have.
    pub const PATTERN_UNKNOWN_FIELD: Code = Code("E0026");
    /// A struct pattern that names one field twice.
    pub const PATTERN_DUPLICATE_FIELD: Code = Code("E0025");
    /// A struct pattern that leaves a field out without a `..`.
    pub const PATTERN_MISSING_FIELD: Code = Code("E0027");
    /// A unit pattern (`E::A`) naming a variant that carries fields.
    pub const PATTERN_MISSING_ARGS: Code = Code("E0532");
    /// A binding named the same as a variant of the type being matched, which
    /// binds instead of matching and swallows every other arm.
    pub const PATTERN_SHADOWS_VARIANT: Code = Code("E0170");
    /// A path qualifier that names no item: `Nope::A` in a pattern is a path
    /// through something that does not exist.
    pub const RESOLVE_FAILED: Code = Code("E0433");
    /// An enum's own name where a value is expected.
    pub const EXPECTED_VALUE_FOUND_ENUM: Code = Code("E0423");
    /// A variant with named fields where a value, or a pattern without braces, was
    /// written: rustc's "expected value, found struct variant".
    pub const STRUCT_VARIANT: Code = Code("E0533");
    /// A pattern binding whose name a tuple struct or an enum variant in scope
    /// already holds.
    pub const SHADOWED_STRUCT: Code = Code("E0530");
    /// A path, an import or a module naming something the reader's module may not
    /// see: rustc's "is private". Both a private item and a private module carry
    /// this code, because that is the code rustc emits for either.
    pub const PRIVATE_ITEM: Code = Code("E0603");
    /// A `use` whose path names nothing: rustc's "unresolved import", quoted at
    /// the longest prefix that failed.
    pub const UNRESOLVED_IMPORT: Code = Code("E0432");
    /// Two `use` declarations binding one name in one module.
    pub const DUPLICATE_IMPORT: Code = Code("E0252");
    /// A `pub use` of an item that is only public within the crate: rustc's
    /// "cannot be re-exported outside".
    pub const RE_EXPORT_ITEM: Code = Code("E0364");
    /// The same, for a module: rustc gives a module its own code.
    pub const RE_EXPORT_MODULE: Code = Code("E0365");
    /// A `use` binding a name an item of the same module already holds. Distinct
    /// from [`Code::DUPLICATE_IMPORT`]: rustc reports the import-versus-item
    /// collision under its own code.
    pub const IMPORT_CONFLICT: Code = Code("E0255");
    /// Two glob imports bringing one name into scope with different targets, used
    /// where the name is: rustc's "`x` is ambiguous", reported at the use rather
    /// than at either import.
    pub const AMBIGUOUS_GLOB: Code = Code("E0659");
    /// A `mod name;` with no `name.rs` or `name/mod.rs` beside the file that
    /// declared it.
    pub const FILE_NOT_FOUND_FOR_MODULE: Code = Code("E0583");
    /// A `mod name;` with both `name.rs` and `name/mod.rs` beside it.
    pub const AMBIGUOUS_MODULE_FILE: Code = Code("E0761");
    /// A struct literal whose path names no struct, variant or union type.
    pub const STRUCT_NOT_FOUND: Code = Code("E0422");
    /// A struct literal whose path names something that is not a struct, variant
    /// or union type — a module or a function. rustc's "expected struct, variant
    /// or union type, found …".
    pub const STRUCT_LIT_NOT_STRUCT: Code = Code("E0574");
    /// A struct literal whose path names a type that is not a struct, variant or
    /// union type at all — an alias of a number, a tuple or an enum, a trait.
    /// rustc's "expected struct, variant or union type, found `u8`", which names
    /// the type rather than the kind of item it found.
    pub const STRUCT_LIT_NOT_A_TYPE: Code = Code("E0071");
    /// A field the reading module may not see: rustc's "field `y` of struct `P`
    /// is private".
    pub const PRIVATE_FIELD: Code = Code("E0616");
    /// A struct literal initialising a field the writing module may not see.
    pub const PRIVATE_FIELD_INIT: Code = Code("E0451");
    /// A method called from outside the module that declares it: rustc's "method
    /// `f` is private". A method is not public because its type is.
    pub const PRIVATE_METHOD: Code = Code("E0624");
    /// A visibility qualifier on an enum variant's field: rustc forbids one
    /// (`E0449`), because a variant's fields are public by construction.
    pub const VARIANT_FIELD_VIS: Code = Code("E0449");
    /// A pattern naming a constant the module does not declare: rustc's "cannot
    /// find unit struct, unit variant or constant".
    pub const NO_CONSTANT_PATTERN: Code = Code("E0531");
    /// A type called as a function — `x()` where `x` is a struct or an enum and no
    /// function of that name exists: rustc's "expected function, found `struct x`".
    pub const NOT_A_FUNCTION: Code = Code("E0423");
    /// A check this compiler has not built yet: the pipeline stops here.
    pub const NOT_BUILT: Code = Code("BUSTY001");
    /// A construct this compiler does not implement: refused by name, never
    /// accepted and never silently dropped.
    pub const UNSUPPORTED: Code = Code("BUSTY002");
    /// An error rustc reports **with no code at all**, so a build system
    /// classifying on codes cannot read it: a literal that does not fit the type
    /// it landed in, a source file that is not UTF-8, a chained comparison, a
    /// struct literal in a loop head, a `||` beside a `let` in a condition, an
    /// `include!` whose file is not there. Every one is the *program* being
    /// invalid — rustc has no code to say it with, and this build attaches one so
    /// that class is something a caller can select rather than a hole.
    ///
    /// The literal that does not fit was the first member, and the const was named
    /// for it until a census found four others wearing the name.
    pub const UNCODED: Code = Code("BUSTY003");
    /// A range pattern whose lower bound is above its upper bound: rustc's
    /// `E0030`, which is its own code because the error is about the pair of
    /// bounds rather than about either one.
    pub const RANGE_BOUND_ORDER: Code = Code("E0030");
    /// A proc macro failed: it panicked, emitted an error diagnostic, produced
    /// tokens that are not items, or the host that was running it died. Distinct
    /// from `BUSTY002`, which is this compiler not implementing what was asked.
    pub const MACRO_FAILED: Code = Code("BUSTY004");
    /// A feature rustc gates behind an unstable one: `mut ref x`'s mutable
    /// by-reference binding, which rustc refuses with "mutable by-reference
    /// bindings are experimental" and the code `E0658`. The code is rustc's
    /// rather than this build's because there is no surface here to implement —
    /// the spelling is not a shape that is missing, it is one rustc declines —
    /// and a case comparing the two compilers compares this code.
    pub const EXPERIMENTAL: Code = Code("E0658");
}

/// One annotated region of source.
#[derive(Clone, Debug)]
pub struct Label {
    pub span: Span,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub level: Level,
    pub code: Option<Code>,
    pub message: String,
    pub labels: Vec<Label>,
    /// The `= note: …` lines below it, in the order they were written. rustc's
    /// own children: an attribute that says what a failed bound prints
    /// (`#[diagnostic::on_unimplemented]`) carries them, and a diagnostic with
    /// none is rendered exactly as before.
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn error(code: Code, span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic { level: Level::Error, code: Some(code), message: message.into(), labels: vec![Label { span, message: String::new() }], notes: Vec::new() }
    }

    pub fn warning(code: Option<Code>, span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic { level: Level::Warning, code, message: message.into(), labels: vec![Label { span, message: String::new() }], notes: Vec::new() }
    }
}

/// The session's sink. Inters each diagnostic so the driver can count errors,
/// emit them in the requested format, and exit with rustc's status.
#[derive(Default, Debug)]
pub struct Diags {
    items: Vec<Diagnostic>,
    errors: u32,
    warnings: u32,
}

impl Diags {
    pub fn new() -> Diags {
        Diags::default()
    }

    pub fn push(&mut self, d: Diagnostic) {
        match d.level {
            Level::Error => self.errors += 1,
            Level::Warning => self.warnings += 1,
            _ => {}
        }
        self.items.push(d);
    }

    pub fn error(&mut self, code: Code, span: Span, message: impl Into<String>) {
        self.push(Diagnostic::error(code, span, message));
    }

    pub fn not_built(&mut self, span: Span, what: &str) {
        self.error(Code::NOT_BUILT, span, format!("{what} is not implemented in this build"));
    }

    /// A failure of the machine rather than of the program or of this compiler: an
    /// output that could not be written, a file that could not be read for a reason
    /// the program does not explain, a linker that would not start. Reported under
    /// [`Code::HOST_FAILURE`], which is the code that makes the run exit 2 instead of
    /// 1 — this build has no verdict about the program, because it never got to
    /// judge it.
    pub fn host_failure(&mut self, span: Span, what: impl Into<String>) {
        self.error(Code::HOST_FAILURE, span, what);
    }

    /// A mark taken before a speculative check, so the diagnostics it invented
    /// can be taken back: a length and the two counters.
    pub fn checkpoint(&self) -> (usize, u32, u32) {
        (self.items.len(), self.errors, self.warnings)
    }

    /// Take back everything pushed since `mark`: a candidate that turned out not
    /// to be the one a call reaches has not made the program ill-typed.
    pub fn rewind(&mut self, mark: (usize, u32, u32)) {
        self.items.truncate(mark.0);
        self.errors = mark.1;
        self.warnings = mark.2;
    }

    pub fn has_errors(&self) -> bool {
        self.errors > 0
    }

    /// Whether a diagnostic already reported says the machine failed rather than
    /// the program. Read from the items rather than counted beside them, so the
    /// `rewind` a speculative check does cannot leave a count behind: a host
    /// failure that was taken back was never reported, and the run's status must
    /// not remember it.
    pub fn has_host_failure(&self) -> bool {
        self.items.iter().any(|d| d.code == Some(Code::HOST_FAILURE))
    }

    pub fn errors(&self) -> u32 {
        self.errors
    }

    pub fn warnings(&self) -> u32 {
        self.warnings
    }

    pub fn items(&self) -> &[Diagnostic] {
        &self.items
    }
}

impl Footprint for Diags {
    fn resident_bytes(&self) -> u64 {
        self.items.iter().map(|d| (d.message.len() + 64) as u64).sum()
    }
}

/// Which rendering the driver asked for (`--error-format`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorFormat {
    Human,
    Short,
    Json,
}

impl ErrorFormat {
    pub fn parse(s: &str) -> Option<ErrorFormat> {
        match s {
            "human" => Some(ErrorFormat::Human),
            "short" => Some(ErrorFormat::Short),
            "json" => Some(ErrorFormat::Json),
            _ => None,
        }
    }
}

/// The JSON object rustc emits per diagnostic, and cargo reads.
///
/// The fields cargo classifies on are `level`, `code.code` and `spans`; the
/// rest is for humans and for tools that read `rendered`.
/// One span resolved to the place a reader would look it up: the file's name and the
/// 1-based line and column of both ends. rustc's JSON carries these and cargo shows
/// them; a byte offset on its own is a span nothing can open.
#[derive(Clone, Debug, Default)]
pub struct Located {
    pub file_name: String,
    pub line_start: u32,
    pub line_end: u32,
    pub column_start: u32,
    pub column_end: u32,
}

pub fn write_json(out: &mut impl Write, d: &Diagnostic, rendered: Option<&str>) -> io::Result<()> {
    write_json_located(out, d, rendered, &|_| Located::default())
}

/// The same object, with each span resolved through `locate`.
pub fn write_json_located(
    out: &mut impl Write,
    d: &Diagnostic,
    rendered: Option<&str>,
    locate: &dyn Fn(Span) -> Located,
) -> io::Result<()> {
    let mut json = String::new();
    json.push_str("{\"$message_type\":\"diagnostic\",\"message\":");
    push_str(&mut json, &d.message);
    json.push_str(",\"code\":");
    match d.code {
        Some(Code(c)) => {
            json.push_str("{\"code\":");
            push_str(&mut json, c);
            json.push_str(",\"explanation\":null}");
        }
        None => json.push_str("null"),
    }
    json.push_str(",\"level\":");
    push_str(&mut json, d.level.as_str());
    json.push_str(",\"spans\":[");
    for (i, label) in d.labels.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        let at = locate(label.span);
        json.push_str("{\"file_name\":");
        push_str(&mut json, &at.file_name);
        let _ = write!(
            json,
            ",\"byte_start\":{},\"byte_end\":{},\"line_start\":{},\"line_end\":{},\"column_start\":{},\"column_end\":{},\"is_primary\":{},\"text\":[],\"label\":{},\"suggested_replacement\":null,\"suggestion_applicability\":null,\"expansion\":null}}",
            label.span.lo,
            label.span.hi(),
            at.line_start,
            at.line_end,
            at.column_start,
            at.column_end,
            i == 0,
            opt_str(&label.message)
        );
    }
    json.push_str("],\"children\":[");
    for (i, note) in d.notes.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        json.push_str("{\"message\":");
        push_str(&mut json, note);
        json.push_str(",\"code\":null,\"level\":\"note\",\"spans\":[],\"children\":[],\"rendered\":null}");
    }
    json.push_str("],\"rendered\":");
    match rendered {
        Some(text) => push_str(&mut json, text),
        None => json.push_str("null"),
    }
    json.push_str("}\n");
    out.write_all(json.as_bytes())
}

fn opt_str(s: &str) -> String {
    if s.is_empty() {
        "null".to_string()
    } else {
        let mut out = String::new();
        push_str(&mut out, s);
        out
    }
}

fn push_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The human form, one line per diagnostic in `short` and a block in `human`.
/// The same text with the location rustc prints under the message: `rendered` for a
/// JSON build and the human format are both this, so a refused `cargo build` names
/// the file, line and column it stopped at. A diagnostic with no place in a file
/// gets no arrow, because a span nothing can open is not a location.
pub fn render_located(d: &Diagnostic, at: &Located) -> String {
    let mut s = String::new();
    let _ = write!(s, "{}", d.level.as_str());
    if let Some(Code(c)) = d.code {
        let _ = write!(s, "[{c}]");
    }
    let _ = writeln!(s, ": {}", d.message);
    if !at.file_name.is_empty() {
        let _ = write!(s, " --> {}:{}:{}\n", at.file_name, at.line_start, at.column_start);
    }
    // The primary label's text, when one carried: this build prints no source
    // snippet to put a caret under, so the text a label would sit beside is named
    // instead of dropped. `#[diagnostic::on_unimplemented(label = …)]` is where one
    // comes from.
    if let Some(label) = d.labels.first() {
        if !label.message.is_empty() {
            let _ = writeln!(s, "  = label: {}", label.message);
        }
    }
    for note in &d.notes {
        let _ = writeln!(s, "  = note: {note}");
    }
    s
}

pub fn render_human(d: &Diagnostic, file_text: Option<&str>) -> String {
    let mut s = String::new();
    let _ = write!(s, "{}", d.level.as_str());
    if let Some(Code(c)) = d.code {
        let _ = write!(s, "[{c}]");
    }
    let _ = writeln!(s, ": {}", d.message);
    if let (Some(label), Some(_text)) = (d.labels.first(), file_text) {
        let _ = writeln!(s, "  --> file {} bytes {}..{}", label.span.file.0, label.span.lo, label.span.hi());
    }
    for note in &d.notes {
        let _ = writeln!(s, "  = note: {note}");
    }
    s
}

/// What a failed read of a source file says about the program that named it.
///
/// Three answers, and the difference matters more than the message: a file that is
/// not there is a fact about the program (rustc's `E0583` for a `mod`, its uncoded
/// `couldn't read` for an `include!`), a file that is there but is not text is also
/// a fact about the program (rustc's uncoded "wasn't a utf-8 file"), and anything
/// else — permission, a directory, a device that returned an error — is the
/// machine, which is [`Code::HOST_FAILURE`]. One decision, here, rather than a kind
/// test repeated at each of the six sites that read a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadFailure {
    /// No file at that path.
    Missing,
    /// A file is there and it is not UTF-8 text.
    NotText,
    /// The machine could not hand the bytes over.
    Host,
}

/// Which of the three a `read` answered with.
pub fn read_failure(error: &io::Error) -> ReadFailure {
    match error.kind() {
        io::ErrorKind::NotFound => ReadFailure::Missing,
        io::ErrorKind::InvalidData => ReadFailure::NotText,
        _ => ReadFailure::Host,
    }
}

#[cfg(test)]
mod tests {
    /// Two constants with one `BUSTY###` string compile, print and compare alike,
    /// so a code assigned twice is two actors wearing one name and nothing in the
    /// type system objects. `BUSTY006` was exactly that: this branch's host
    /// failure and a landed derive row both took it, and the conformance gate read
    /// a `#[derive(Default)]` refusal as a host that had failed.
    ///
    /// The list is read from this file's own text rather than written out a second
    /// time, so a constant added tomorrow is checked without anybody remembering
    /// this test exists.
    #[test]
    fn every_busty_code_is_distinct() {
        let source = include_str!("lib.rs");
        let mut seen: Vec<&str> = Vec::new();
        let mut rest = source;
        while let Some(at) = rest.find("Code(\"BUSTY") {
            let after = &rest[at + "Code(\"".len()..];
            let end = after.find('"').expect("a closed string literal");
            let code = &after[..end];
            assert!(
                !seen.contains(&code),
                "`{code}` is defined twice, and two actors sharing a code is the one thing a \
                 build system cannot untangle"
            );
            seen.push(code);
            rest = &after[end..];
        }
        assert!(seen.len() >= 7, "the scan found {} codes, which is too few to be reading the file", seen.len());
    }
}
