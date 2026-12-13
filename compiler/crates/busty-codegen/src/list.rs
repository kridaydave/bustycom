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
//! Nothing here decides whether an element is storable: an element that owns a
//! buffer is refused by the checker before a body reaches this layer, because a
//! node copies the value's bytes and the buffer behind them would leak when the
//! node is freed.

use busty_mir::{Local, Operand};
use busty_store::{BuiltinKind, Ty};

use crate::hashmap::store_option_value;
use crate::{size_of, sized_llvm, value_of, CodegenItem, TempCounter};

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

/// The element type behind a `&LinkedList<T>`: the instantiation's one argument.
fn element_ty(item: &CodegenItem<'_>, list: Ty) -> Result<Ty, String> {
    let def = match list {
        Ty::Ref { def, .. } => def,
        Ty::Adt(def) => def,
        other => return Err(format!("a list operation over `{}`, which is not a `LinkedList`", other.name())),
    };
    item.builtin_row(def)
        .filter(|row| row.kind == BuiltinKind::LinkedList)
        .and_then(|row| row.args.first().copied())
        .ok_or_else(|| "a `LinkedList` instantiation with no element type".to_owned())
}

/// The element a `for` loop's binding refers to: `&T` is the loop's item, so the
/// node walk needs the width of what the reference points at.
fn pointee_ty(ty: Ty) -> Result<Ty, String> {
    match ty {
        Ty::PrimRef { elem, .. } | Ty::RawPtr { elem, .. } => Ok(elem.ty()),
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
                    ir.push_str(&format!("  store {text} {value}, ptr %{slot}, align {align}\n"));
                    (format!("%{slot}"), size_of(item, value_ty))
                }
                None => ("null".to_owned(), 0),
            };
            ir.push_str(&format!(
                "  call void @busty_list_{op}(ptr noundef {this}, ptr noundef {slot}, i64 noundef {bytes})\n"
            ));
            Ok(())
        }
        "__busty_list_not_built" => Err(format!(
            "{}a `LinkedList` method this build does not implement: the model's surface is `new`, `push_front`, `push_back`, `pop_front`, `pop_back`, `len`, `is_empty`, `clear` and `for item in &list`",
            crate::CODEGEN_REFUSAL
        )),
        "__busty_list_len" => {
            let (this, _) = argument(0, temps, ir)?;
            // The length is the value's own third word: `len` is a load, not a
            // walk, and a `LinkedList` is three words because rustc's is.
            let at = temps.next();
            let len = temps.next();
            ir.push_str(&format!("  %{at} = getelementptr i8, ptr {this}, i64 16\n"));
            ir.push_str(&format!("  %{len} = load i64, ptr %{at}, align 8\n"));
            ir.push_str(&format!("  store i64 %{len}, ptr %l{}\n", dest.0));
            Ok(())
        }
        "__busty_list_clear" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let elem = element_ty(item, this_ty)?;
            ir.push_str(&format!(
                "  call void @busty_list_clear(ptr noundef {this}, i64 noundef {})\n",
                size_of(item, elem)
            ));
            Ok(())
        }
        other => Err(format!(
            "{}the list operation `{other}` has no emission in this backend",
            crate::CODEGEN_REFUSAL
        )),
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
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (this, _) = crate::place_address(item, list_place, temps, ir)?;
    // A miss writes nothing into the payload, so the slot starts zeroed: the tag
    // is what says whether the value is there, and no branch reads a payload beside
    // a false tag.
    let payload = temps.slot(&item.llvm(elem));
    ir.push_str(&format!("  store {} zeroinitializer, ptr %{payload}\n", item.llvm(elem)));
    let op = match from_front {
        true => "pop_front",
        false => "pop_back",
    };
    let status = temps.next();
    ir.push_str(&format!(
        "  %{status} = call i32 @busty_list_{op}(ptr noundef {this}, ptr noundef %{payload}, i64 noundef {})\n",
        size_of(item, elem)
    ));
    let loaded = temps.next();
    ir.push_str(&format!("  %{loaded} = load {}, ptr %{payload}\n", item.llvm(elem)));
    store_option_value(item, dest, elem, &format!("%{status}"), &format!("%{loaded}"), temps, ir);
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
    let elem = pointee_ty(dest_ty)?;
    let held = temps.next();
    ir.push_str(&format!("  %{held} = load i64, ptr %l{}\n", cursor.0));
    let node = temps.next();
    ir.push_str(&format!("  %{node} = inttoptr i64 %{held} to ptr\n"));
    ir.push_str(&format!("  store ptr %{node}, ptr %l{}\n", dest.0));
    let next = temps.next();
    ir.push_str(&format!(
        "  %{next} = call ptr @busty_list_next(ptr noundef %{node}, i64 noundef {})\n",
        size_of(item, elem)
    ));
    let moved = temps.next();
    ir.push_str(&format!("  %{moved} = ptrtoint ptr %{next} to i64\n"));
    ir.push_str(&format!("  store i64 %{moved}, ptr %l{}\n", cursor.0));
    Ok(())
}

/// The nodes a `LinkedList` binding owns go back to the allocator where the
/// binding dies, through the same `clear` a program calls: the runtime walks the
/// chain, and the value's three words are the program's own.
pub fn emit_glue(item: &CodegenItem<'_>, def: busty_store::DefId, pointer: &str, ir: &mut String) {
    let Some(elem) = item.builtin_row(def).and_then(|row| row.args.first().copied()) else {
        return;
    };
    ir.push_str(&format!(
        "  call void @busty_list_clear(ptr noundef {pointer}, i64 noundef {})\n",
        size_of(item, elem)
    ));
}
