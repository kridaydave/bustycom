//! The `LinkedList` model's calls.
//!
//! The list itself is `std_runtime.c`'s: a doubly linked chain of separately
//! allocated nodes, with the head, the tail and the length in the value the
//! program holds. What this module decides is what the backend knows and the
//! runtime cannot — how wide the element here is, which entry point an operation
//! is, and the shape of the answer (an `Option<T>` a pop builds from a status and
//! a slot).
//!
//! A node is `{ value, next, prev }` with the value first, so the address a
//! runtime call hands back for a pop's payload is a node's own address. The
//! element's *size* is the only thing passed across: the runtime puts the links
//! at the size rounded up to eight and eight bytes past that, which is the same
//! layout on both sides and the one `busty_list_next` walks.
//!
//! A node owns its element, so emptying a list **runs the element's destructor**
//! — `clear` and the end of a binding both drain through `emit_drain`, which pops
//! one node at a time and releases the value out of it through the same `emit_drop`
//! a struct's field is released through. That is the question this module does not
//! answer by enumerating types: whether a value needs releasing is `needs_glue`,
//! the emitter's own predicate, so an `impl Drop`, a struct holding a `Vec`, a
//! tuple of either and a `Box` around either are one path and none of them leaks.
//!
//! What the *checker* admits is narrower than this module's vocabulary, and the
//! difference is deliberate: an element must be a number, a `bool`, a `char`, or a
//! struct/enum whose layout owns nothing this build's release cannot give back. A
//! bare `String`, `Vec`, `Box` or `Option` element is **refused by name**, as is a
//! struct, enum, tuple or array that holds a `String` anywhere behind its layout
//! (a field, a field's field, or behind a `Box`) — refused because the value would
//! leak, not because the drain could not run. Widening that guard is a change to
//! the checker's predicate, not to this module.

use busty_mir::{Local, Operand};
use busty_store::{BuiltinKind, Ty};

use crate::hashmap::store_option_value;
use crate::{size_of, sized_llvm, value_of, CodegenItem, Glues, TempCounter};

/// The runtime functions a module that names a `LinkedList` declares. Every one is
/// defined in `std_runtime.c` and linked into every binary.
pub const DECLARATIONS: [&'static str; 6] = [
    "declare void @busty_list_push_back(ptr noundef, ptr noundef, i64 noundef)",
    "declare void @busty_list_push_front(ptr noundef, ptr noundef, i64 noundef)",
    "declare i32 @busty_list_pop_front(ptr noundef, ptr noundef, i64 noundef)",
    "declare i32 @busty_list_pop_back(ptr noundef, ptr noundef, i64 noundef)",
    "declare ptr @busty_list_next(ptr noundef, i64 noundef)",
    "declare void @busty_list_clear(ptr noundef, i64 noundef)",
];

/// Whether a prelude name is one of the model's leaves rather than a declared body.
pub fn is_list_name(name: &str) -> bool {
    name.starts_with("__busty_list_")
}

/// Whether a type is the prelude's `LinkedList`.
pub fn is_list_adt(item: &CodegenItem<'_>, def: busty_store::DefId) -> bool {
    item.builtin_kind(def) == Some(BuiltinKind::LinkedList)
}

/// The element a `for` loop's binding refers to: `&T` is the loop's item, so the
/// node walk needs the width of what the reference points at.
fn pointee_ty(item: &CodegenItem<'_>, ty: Ty) -> Result<Ty, String> {
    match ty {
        Ty::PrimRef { elem, .. } | Ty::RawPtr { elem, .. } => Ok(crate::elem_ty(item, elem)),
        Ty::Ref { def, .. } | Ty::Adt(def) => Ok(Ty::Adt(def)),
        other => Err(format!("a `LinkedList` iteration yielding `{}`", other.name())),
    }
}

/// Lower one of the model's named calls.
pub fn emit(
    item: &CodegenItem<'_>,
    name: &str,
    args: &[Operand],
    dest: Local,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let argument = |index: usize, temps: &mut TempCounter, ir: &mut String| -> Result<(String, Ty), String> {
        match args.get(index) {
            Some(operand) => value_of(item, operand, temps, ir),
            None => Err(format!("`{name}` was called with {} arguments and needs {}", args.len(), index + 1)),
        }
    };
    match name {
        "__busty_list_push_back" | "__busty_list_push_front" => {
            let (this, _) = argument(0, temps, ir)?;
            let (value, value_ty) = argument(1, temps, ir)?;
            // The value is copied into the node, so the runtime reads it from an
            // address: the operand's own value goes to a slot of its type first.
            let op = match name {
                "__busty_list_push_back" => "push_back",
                _ => "push_front",
            };
            // A zero-sized element is a node with no payload bytes, and the
            // runtime's layout already carries that: `size = 0` and no address.
            let (slot, bytes) = match sized_llvm(item, value_ty) {
                Some((text, align)) => {
                    let slot = temps.slot(&item.llvm(value_ty));
                    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", text, value, slot, align), ir); };
                    (format!("%{slot}"), size_of(item, value_ty))
                }
                None => ("null".to_owned(), 0),
            };
            { crate::text::w(format_args!("  call void @busty_list_{}(ptr noundef {}, ptr noundef {}, i64 noundef {})\n", op, this, slot, bytes), ir); };
            Ok(())
        }
        // Each method that is declared and not lowered names itself, so a program
        // that meets one reads which call it was and not only that some call was
        // missing.
        "__busty_list_insert_not_built" => Err(format!(
            "{}`LinkedList::insert` is not implemented in this build: an insert at an index is a walk to the node and a splice into the chain, and the model here has no index",
            crate::CODEGEN_REFUSAL
        )),
        "__busty_list_append_not_built" => Err(format!(
            "{}`LinkedList::append` is not implemented in this build: it would splice another list's nodes onto this one, which needs the two lists to agree on a node layout the model does not carry",
            crate::CODEGEN_REFUSAL
        )),
        "__busty_list_split_off_not_built" => Err(format!(
            "{}`LinkedList::split_off` is not implemented in this build: it is a walk to the split point and a second list of the tail, which the model does not lower",
            crate::CODEGEN_REFUSAL
        )),
        "__busty_list_len" => {
            let (this, _) = argument(0, temps, ir)?;
            // The length is the value's own third word: `len` is a load, not a
            // walk, and a `LinkedList` is three words because rustc's is.
            let at = temps.next();
            let len = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 16\n", at, this), ir); };
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}, align 8\n", len, at), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", len, dest.0), ir); };
            Ok(())
        }
        other => Err(format!(
            "{}the list operation `{other}` has no emission in this backend",
            crate::CODEGEN_REFUSAL
        )),
    }
}

/// Empty a list, running each element's destructor: a pop per node, the value
/// released out of the slot it landed in by the same `emit_drop` a field of a
/// struct is released by, and the node already given back by the pop.
///
/// The pop happens before the release, so a destructor that reaches back into the
/// list sees it one shorter — which is what rustc's `clear` does, and what makes a
/// `Drop` that observes the list it was in read the same length under both
/// compilers. A destructor that panics inside this loop ends the process through
/// this build's panic path; there is no partial drain a walker could resume,
/// because the list has no record of one.
///
/// An element that owns nothing takes the runtime's own walk (`busty_list_clear`),
/// which is one call rather than a loop and is what every integer list pays.
pub fn emit_drain(
    item: &CodegenItem<'_>,
    list: &str,
    elem: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    let size = size_of(item, elem);
    // The fast path is for a value with no destructor at all — a number, a `bool`,
    // a `char` — and nothing else: a scalar element has nothing to release, so one
    // `busty_list_clear` call is the whole drain. Every other admitted element is a
    // struct or an enum, and its destructor is its glue.
    if matches!(elem, Ty::Bool | Ty::Char | Ty::Int(_) | Ty::Float(_)) {
        { crate::text::w(format_args!("  call void @busty_list_clear(ptr noundef {}, i64 noundef {})\n", list, size), ir); };
        return Ok(());
    }
    let slot = temps.slot(&item.llvm(elem));
    let again = temps.label();
    let take = temps.label();
    let done = temps.label();
    { crate::text::w(format_args!("  br label %{}\n", again), ir); };
    { crate::text::w(format_args!("{}:\n", again), ir); };
    let had = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @busty_list_pop_front(ptr noundef {}, ptr noundef %{}, i64 noundef {})\n", had, list, slot, size), ir); };
    let more = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", more, had), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", more, take, done), ir); };
    { crate::text::w(format_args!("{}:\n", take), ir); };
    emit_release_value(item, elem, &format!("%{slot}"), temps, ir, glues)?;
    { crate::text::w(format_args!("  br label %{}\n", again), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    Ok(())
}

/// Release the value at `address`, whatever owns it: a struct's or an enum's glue,
/// a `Vec`'s live elements and buffer, or a `String`'s buffer. The three shapes are
/// the vocabulary the emitter has for "a value at an address gave up what it
/// owns", which is why this is a match on the same arms `emit_drop` and the vec
/// free already use and not a predicate of its own.
///
/// The `String` and `Vec` arms cannot be reached by an admitted element today —
/// the checker refuses a bare `String`, `Vec`, `Box` or `Option` element, and one
/// that holds a `String` anywhere — so what actually releases an element here is
/// its glue. They stay because they are the release a widened guard would want,
/// and a reader should not have to work out which of the three arms is live.
fn emit_release_value(
    item: &CodegenItem<'_>,
    ty: Ty,
    address: &str,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    match ty {
        // A `String` is its header and its buffer: the first word is the buffer,
        // and the allocator takes it back. `needs_glue` says a `String` needs
        // nothing, which is true of its glue and not of its buffer.
        Ty::String => {
            let data = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", data, address), ir); };
            { crate::text::w(format_args!("  call void @free(ptr noundef %{})\n", data), ir); };
            Ok(())
        }
        Ty::Vec { elem } => crate::emit_vec_release(item, elem, address, None, temps, ir, glues),
        // An aggregate is released by its own glue, and only when the emitter says
        // it has glue to run: a type whose release would be no bytes has no glue
        // function, and a call to one that was never emitted is a link error rather
        // than a quiet no-op. The checker refuses an element whose layout holds
        // something this question cannot see, so an inert aggregate here really is
        // inert.
        other if crate::needs_glue(item, other) => crate::emit_drop(item, other, address.to_owned(), temps, ir, glues),
        _ => Ok(()),
    }
}

/// One pop: the runtime takes the node off the end the flag names, writes the
/// value into a slot this side owns, and the slot and the call's status build the
/// `Option<T>` the program gets.
pub fn emit_pop(
    item: &CodegenItem<'_>,
    list_place: &busty_mir::Place,
    elem: Ty,
    from_front: bool,
    dest: Local,
    dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (this, _) = crate::place_address(item, list_place, temps, ir)?;
    // A miss writes nothing into the payload, so the slot starts zeroed: the tag
    // is what says whether the value is there, and no branch reads a payload beside
    // a false tag.
    let payload = temps.slot(&item.llvm(elem));
    { crate::text::w(format_args!("  store {} zeroinitializer, ptr %{}\n", item.llvm(elem), payload), ir); };
    let op = match from_front {
        true => "pop_front",
        false => "pop_back",
    };
    let status = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @busty_list_{}(ptr noundef {}, ptr noundef %{}, i64 noundef {})\n", status, op, this, payload, size_of(item, elem)), ir); };
    let loaded = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", loaded, item.llvm(elem), payload), ir); };
    store_option_value(item, dest, dest_ty, elem, &format!("%{status}"), &format!("%{loaded}"), temps, ir);
    Ok(())
}

/// One turn of `for item in &list`: the node at the cursor becomes the loop's
/// reference, and the cursor moves to the next node (`null` at the end, which is
/// what ends the loop). The cursor is a `usize` local holding a node address, so
/// this is one load, one walk and one store back.
pub fn emit_step(
    item: &CodegenItem<'_>,
    cursor: Local,
    dest: Local,
    dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let elem = pointee_ty(item, dest_ty)?;
    let held = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %l{}\n", held, cursor.0), ir); };
    let node = temps.next();
    { crate::text::w(format_args!("  %{} = inttoptr i64 %{} to ptr\n", node, held), ir); };
    { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", node, dest.0), ir); };
    let next = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @busty_list_next(ptr noundef %{}, i64 noundef {})\n", next, node, size_of(item, elem)), ir); };
    let moved = temps.next();
    { crate::text::w(format_args!("  %{} = ptrtoint ptr %{} to i64\n", moved, next), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", moved, cursor.0), ir); };
    Ok(())
}

/// The nodes a `LinkedList` binding owns go back to the allocator where the
/// binding dies, through the same `clear` a program calls: the runtime walks the
/// chain, and the value's three words are the program's own.
pub fn emit_glue(
    item: &CodegenItem<'_>,
    def: busty_store::DefId,
    pointer: &str,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    let Some(elem) = item.builtin_row(def).and_then(|row| row.args.first().copied()) else {
        return Ok(());
    };
    emit_drain(item, pointer, elem, temps, ir, glues)
}
