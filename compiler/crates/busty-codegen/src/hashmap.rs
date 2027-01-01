//! The `HashMap` table's calls.
//!
//! The table itself is `hashmap_runtime.c`, beside the driver: open addressing
//! with linear probing, FNV-1a over the key's bytes, and a load factor of three
//! quarters with tombstones. What this module does is the part the backend knows
//! and the runtime cannot: how wide a key and a value are here, which of the
//! runtime's entry points an operation is, and the shape of the answer — an
//! `Option<&V>`, an `Option<V>`, a reference, a slot index.
//!
//! Nothing here decides whether a key is hashable: the type checker refused a key
//! without a width before a body reached this layer, so a `Ty` that is not a
//! scalar or a `&str` here is this compiler's own defect rather than a program's.
//!
//! Two facts about the runtime's ABI are stated here rather than discovered: this
//! build targets LP64 (x86-64 Linux), so a C `size_t` is an `i64` and a slot index
//! is one, and an `Entry<K, V>` is a pointer and then the key, which puts the key
//! at the pointer's width rounded up to the key's own alignment — 8 for every key
//! this build admits.

use busty_mir::{Local, Operand};
use busty_store::{BuiltinKind, Intrinsic, Ty};

use crate::{align_of, size_of, value_of, CodegenItem, TempCounter};

/// The runtime functions a module that names a map declares. Every one is defined
/// in `hashmap_runtime.c` and linked into every binary, because a dependency's
/// archived calls are only resolvable at the binary's own link.
pub const DECLARATIONS: [&'static str; 12] = [
    "declare ptr @busty_map_new(i64 noundef, i64 noundef, i64 noundef, i32 noundef)",
    "declare i32 @busty_map_insert(ptr noundef, ptr noundef, ptr noundef, ptr noundef)",
    "declare ptr @busty_map_get(ptr noundef, ptr noundef)",
    "declare i32 @busty_map_contains(ptr noundef, ptr noundef)",
    "declare i32 @busty_map_remove(ptr noundef, ptr noundef, ptr noundef)",
    "declare i64 @busty_map_len(ptr noundef)",
    "declare ptr @busty_map_or_insert(ptr noundef, ptr noundef, ptr noundef)",
    "declare i64 @busty_map_next(ptr noundef, i64 noundef)",
    "declare ptr @busty_map_key_at(ptr noundef, i64 noundef)",
    "declare ptr @busty_map_val_at(ptr noundef, i64 noundef)",
    "declare void @busty_map_free(ptr noundef)",
    "declare void @busty_map_clear(ptr noundef)",
];

/// Whether an intrinsic is one of the table's.
pub fn is_map(intrinsic: Intrinsic) -> bool {
    intrinsic.is_map()
}

/// Whether a type is the prelude's `HashMap` or its `HashSet`.
pub fn is_map_adt(item: &CodegenItem<'_>, def: busty_store::DefId) -> bool {
    item.builtin_row(def).is_some_and(|row| matches!(row.kind, BuiltinKind::HashMap | BuiltinKind::HashSet))
}

/// The element behind a `HashSet<T>`: the table's key, with no value column.
fn set_elem(item: &CodegenItem<'_>, ty: Ty) -> Result<Ty, String> {
    let Ty::Adt(def) = ty else {
        return Err(format!("a set operation over `{}`, which is not a set", ty.name()));
    };
    let row = item.builtin_row(def).filter(|row| row.kind == BuiltinKind::HashSet);
    let Some(row) = row else {
        return Err("a set operation over a type that is not the prelude's `HashSet`".to_owned());
    };
    row.args.first().copied().ok_or_else(|| "a set instantiation with no element".to_owned())
}

/// A text-equality ADT key (`proc_macro2::Ident`) is stored as the `String`
/// its Display text names, at the runtime's text kind.
fn is_text_hash_key(item: &CodegenItem<'_>, key: Ty) -> bool {
    match key {
        Ty::Adt(def) => item.type_names.get(def).is_some_and(|path| path == "Ident" || path.ends_with("::Ident")),
        _ => false,
    }
}

/// Whether the table owns the buffer an element's words point at: a `String`
/// does, and so does a text-hash ADT key stored as one.
fn elem_is_owned(item: &CodegenItem<'_>, elem: Ty) -> bool {
    elem == Ty::String || is_text_hash_key(item, elem)
}

/// The key's and the value's types behind a `HashMap<K, V>`.
fn map_parts(item: &CodegenItem<'_>, ty: Ty) -> Result<(Ty, Ty), String> {
    let Ty::Adt(def) = ty else {
        return Err(format!("a map operation over `{}`, which is not a map", ty.name()));
    };
    let row = item.builtin_row(def).filter(|row| row.kind == BuiltinKind::HashMap);
    let Some(row) = row else {
        return Err("a map operation over a type that is not the prelude's `HashMap`".to_owned());
    };
    match (row.args.first().copied(), row.args.get(1).copied()) {
        (Some(key), Some(value)) => Ok((key, value)),
        _ => Err("a map instantiation with no key or no value".to_owned()),
    }
}

/// The width the runtime hashes and compares a key at, and the kind code it
/// reads: 0 for a `&str`, whose slot is a pointer and a length and whose bytes
/// are the string's own, and the scalar's size otherwise.
fn key_shape(item: &CodegenItem<'_>, key: Ty) -> Result<(u64, u64), String> {
    match key {
        // A `String` key is its three words (ptr, len, cap) in the slot; the
        // kind-0 runtime path reads only ptr+len from the first sixteen bytes,
        // which is the same pair a `&str` lookup presents — so insert by value
        // and lookup by `&str` hash and compare identically.
        Ty::Str => Ok((16, 0)),
        Ty::String => Ok((24, 0)),
        Ty::Bool => Ok((1, 1)),
        Ty::Char => Ok((4, 4)),
        Ty::Int(int) => {
            let width = u64::from(int.bits() / 8);
            Ok((width, width))
        }
        // A type of this crate's own whose bytes are its value: the slot is its
        // layout, and the width the runtime hashes and compares is the same
        // number — the checker admitted it only for a shape with no padding and
        // no field a pointer, where byte equality is the derived `Eq`.
        Ty::Adt(def) if is_text_hash_key(item, key) => {
            let _ = def;
            Ok((24, 0))
        }
        Ty::Adt(_) => {
            let width = size_of(item, key);
            Ok((width, width))
        }
        other => Err(format!(
            "a map keyed by `{}`: the type checker admits an integer, a `bool`, a `char`, a `&str` and a type whose bytes are its value",
            other.name()
        )),
    }
}

/// One operand as a value, plus the address it is read at. The runtime takes keys
/// and values by address, so a value is stored into a slot of its own first —
/// never mutated, and never broader than the type it was checked as.
fn address_of(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, Ty), String> {
    let (value, ty) = value_of(item, operand, temps, ir)?;
    let slot = temps.slot(&item.llvm(ty));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(ty), value, slot, align_of(item, ty)), ir); };
    Ok((format!("%{slot}"), ty))
}

/// A lookup's key as an address. A lookup takes `&K`, so the operand's value *is*
/// the key's address for every key but a `&str`, whose value is the pointer and
/// length pair a slot holds and which is therefore stored into a slot of its own
/// first.
fn key_address(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let (value, ty) = value_of(item, operand, temps, ir)?;
    match ty {
        Ty::PrimRef { .. } | Ty::Ref { .. } => Ok(value),
        _ => {
            let slot = temps.slot(&item.llvm(ty));
            { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(ty), value, slot, align_of(item, ty)), ir); };
            Ok(format!("%{slot}"))
        }
    }
}

/// The table's block address inside a map value: the struct's first field.
fn block_of(item: &CodegenItem<'_>, value: &str, ty: Ty, temps: &mut TempCounter, ir: &mut String) -> String {
    let block = temps.next();
    { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", block, item.llvm(ty), value), ir); };
    block
}

/// The `Option<V>` a runtime call's status and a slot holding the payload build:
/// a tag from the status and the value beside it.
pub(crate) fn store_option_value(
    item: &CodegenItem<'_>,
    dest: Local,
    option_ty: Ty,
    value_ty: Ty,
    status: &str,
    payload: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) {
    let tag = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i32 {}, 0\n", tag, status), ir); };
    // An option whose payload leaves a bit pattern unused *is* that payload: the
    // runtime's `None` is written as the pattern, not as a tag beside it.
    if let Some(niche) = busty_store::option_niche(option_ty, item.layouts) {
        let none = crate::niche_none_text(item, item.llvm(option_ty).as_str(), niche);
        let value_ty_text = item.llvm(value_ty);
        let chosen = temps.next();
        { crate::text::w(format_args!("  %{} = select i1 %{}, {} {}, {} {}\n", chosen, tag, value_ty_text, payload, value_ty_text, none), ir); };
        { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", value_ty_text, chosen, dest.0), ir); };
        return;
    }
    let first = temps.next();
    let second = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {{ i1, {} }} undef, i1 %{}, 0\n", first, item.llvm(value_ty), tag), ir); };
    { crate::text::w(format_args!("  %{} = insertvalue {{ i1, {} }} %{}, {} {}, 1\n", second, item.llvm(value_ty), first, item.llvm(value_ty), payload), ir); };
    { crate::text::w(format_args!("  store {{ i1, {} }} %{}, ptr %l{}\n", item.llvm(value_ty), second, dest.0), ir); };
}

/// Lower one map operation.
pub fn emit(
    item: &CodegenItem<'_>,
    intrinsic: Intrinsic,
    args: &[Operand],
    dest: Local,
    dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let argument = |index: usize, temps: &mut TempCounter, ir: &mut String| -> Result<(String, Ty), String> {
        match args.get(index) {
            Some(operand) => value_of(item, operand, temps, ir),
            None => Err(format!("a map operation was called with {} arguments and needs {}", args.len(), index + 1)),
        }
    };
    let arity = |index: usize| -> Result<(), String> {
        match args.len() >= index {
            true => Ok(()),
            false => Err(format!("a map operation was called with {} arguments and needs {index}", args.len())),
        }
    };
    match intrinsic {
        Intrinsic::MapNew => {
            arity(0)?;
            let (key, value) = map_parts(item, dest_ty)?;
            let (_, kind) = key_shape(item, key)?;
            let held = temps.next();
            let called = temps.next();
            // A map owns no key buffer: an `Entry<K, V>` carries the key the
            // program moved in, and that copy is the one the struct's glue gives
            // back — a table that freed the same buffer would free it twice.
            { crate::text::w(format_args!("  %{} = call ptr @busty_map_new(i64 noundef {}, i64 noundef {}, i64 noundef {}, i32 noundef 0)\n", called, size_of(item, key), size_of(item, value), kind), ir); };
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr %{}, 0\n", held, item.llvm(dest_ty), called), ir); };
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", item.llvm(dest_ty), held, dest.0), ir); };
        }
        Intrinsic::MapInsert => {
            arity(3)?;
            let (map, map_ty) = argument(0, temps, ir)?;
            let (_, value) = map_parts(item, map_ty)?;
            let block = block_of(item, &map, map_ty, temps, ir);
            // `insert` takes the key by value, so it is stored where the runtime can
            // read it — a `&str` as its two words, every other key as itself.
            let (key_ptr, _) = address_of(item, &args[1], temps, ir)?;
            let (value_ptr, _) = address_of(item, &args[2], temps, ir)?;
            let replaced = temps.next();
            // A miss writes nothing into the payload slot, so it starts zeroed: the
            // option's tag is what says whether the value is there, and a load of
            // an `undef` beside a false tag is a value no branch reads.
            let old = temps.slot(&item.llvm(value));
            { crate::text::w(format_args!("  store {} zeroinitializer, ptr %{}\n", item.llvm(value), old), ir); };
            { crate::text::w(format_args!("  %{} = call i32 @busty_map_insert(ptr noundef %{}, ptr noundef {}, ptr noundef {}, ptr noundef %{})\n", replaced, block, key_ptr, value_ptr, old), ir); };
            let loaded = temps.next();
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", loaded, item.llvm(value), old), ir); };
            store_option_value(item, dest, dest_ty, value, &format!("%{replaced}"), &format!("%{loaded}"), temps, ir);
        }
        Intrinsic::MapRemove => {
            arity(2)?;
            let (map, map_ty) = argument(0, temps, ir)?;
            let (_, value) = map_parts(item, map_ty)?;
            let block = block_of(item, &map, map_ty, temps, ir);
            let key_ptr = key_address(item, &args[1], temps, ir)?;
            let replaced = temps.next();
            // The runtime writes the removed value into a slot of its own: `remove`
            // has no value to pass in, only one to hand back.
            let payload = temps.slot(&item.llvm(value));
            { crate::text::w(format_args!("  store {} zeroinitializer, ptr %{}\n", item.llvm(value), payload), ir); };
            { crate::text::w(format_args!("  %{} = call i32 @busty_map_remove(ptr noundef %{}, ptr noundef {}, ptr noundef %{})\n", replaced, block, key_ptr, payload), ir); };
            let loaded = temps.next();
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", loaded, item.llvm(value), payload), ir); };
            store_option_value(item, dest, dest_ty, value, &format!("%{replaced}"), &format!("%{loaded}"), temps, ir);
        }
        Intrinsic::MapGet | Intrinsic::MapGetMut => {
            arity(2)?;
            let (map, map_ty) = argument(0, temps, ir)?;
            let block = block_of(item, &map, map_ty, temps, ir);
            let key_ptr = key_address(item, &args[1], temps, ir)?;
            // `Option<&V>` is the reference: the runtime's null answer *is* `None`,
            // and a hit is the address it wrote.
            let found = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @busty_map_get(ptr noundef %{}, ptr noundef {})\n", found, block, key_ptr), ir); };
            let option_ty_text = item.llvm(dest_ty);
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", option_ty_text, found, dest.0), ir); };
        }
        Intrinsic::MapContains => {
            arity(2)?;
            let (map, map_ty) = argument(0, temps, ir)?;
            let block = block_of(item, &map, map_ty, temps, ir);
            let key_ptr = key_address(item, &args[1], temps, ir)?;
            let status = temps.next();
            let flag = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_map_contains(ptr noundef %{}, ptr noundef {})\n", status, block, key_ptr), ir); };
            { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", flag, status), ir); };
            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", flag, dest.0), ir); };
        }
        Intrinsic::MapLen => {
            arity(1)?;
            let (map, map_ty) = argument(0, temps, ir)?;
            let block = block_of(item, &map, map_ty, temps, ir);
            let len = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @busty_map_len(ptr noundef %{})\n", len, block), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", len, dest.0), ir); };
        }
        // `entry(k)` is a value the program holds: the block, and the key it was
        // asked about. `or_insert` takes the pair back rather than an index, so a
        // growth between the two calls cannot leave a stale slot behind.
        Intrinsic::MapEntry => {
            arity(2)?;
            let (map, map_ty) = argument(0, temps, ir)?;
            let block = block_of(item, &map, map_ty, temps, ir);
            let (key_ptr, key_ty) = address_of(item, &args[1], temps, ir)?;
            let key_value = temps.next();
            let first = temps.next();
            let second = temps.next();
            { crate::text::w(format_args!("  %{} = load {}, ptr {}\n", key_value, item.llvm(key_ty), key_ptr), ir); };
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr %{}, 0\n", first, item.llvm(dest_ty), block), ir); };
            { crate::text::w(format_args!("  %{} = insertvalue {} %{}, {} %{}, 1\n", second, item.llvm(dest_ty), first, item.llvm(key_ty), key_value), ir); };
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", item.llvm(dest_ty), second, dest.0), ir); };
        }
        Intrinsic::MapOrInsert => {
            arity(2)?;
            let (entry, entry_ty) = argument(0, temps, ir)?;
            let Ty::Adt(entry_def) = entry_ty else {
                return Err(format!("`or_insert` over `{}`, which is not an entry", entry_ty.name()));
            };
            let (key, value) = map_parts_entry(item, entry_def)?;
            // The entry is held in a slot of its own so its two fields have
            // addresses: the block at offset 0 and the key at the next multiple of
            // the key's own alignment, which is where the layout put it.
            let slot = temps.slot(&item.llvm(entry_ty));
            { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(entry_ty), entry, slot, align_of(item, entry_ty)), ir); };
            let block = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", block, slot), ir); };
            // `Entry<K, V>` is a pointer and then the key: the key's offset is the
            // pointer's width, rounded up to the key's own alignment — 8 for every
            // key this build admits.
            let key_at = 8u64.next_multiple_of(align_of(item, key));
            let key_ptr = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", key_ptr, slot, key_at), ir); };
            let (value_ptr, _) = address_of(item, &args[1], temps, ir)?;
            let found = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @busty_map_or_insert(ptr noundef %{}, ptr noundef %{}, ptr noundef {})\n", found, block, key_ptr, value_ptr), ir); };
            let _ = value;
            { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", found, dest.0), ir); };
        }
        Intrinsic::MapNext => {
            arity(2)?;
            let (map, map_ty) = argument(0, temps, ir)?;
            let block = block_of(item, &map, map_ty, temps, ir);
            let (from, _) = argument(1, temps, ir)?;
            let slot = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @busty_map_next(ptr noundef %{}, i64 noundef {})\n", slot, block, from), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", slot, dest.0), ir); };
        }
        Intrinsic::MapKeyAt | Intrinsic::MapValAt => {
            arity(2)?;
            let (map, map_ty) = argument(0, temps, ir)?;
            let (key, _) = map_parts(item, map_ty)?;
            let block = block_of(item, &map, map_ty, temps, ir);
            let (slot, _) = argument(1, temps, ir)?;
            let address = temps.next();
            let callee = match intrinsic {
                Intrinsic::MapKeyAt => "busty_map_key_at",
                _ => "busty_map_val_at",
            };
            { crate::text::w(format_args!("  %{} = call ptr @{}(ptr noundef %{}, i64 noundef {})\n", address, callee, block, slot), ir); };
            // A `&str` key is a pointer and a length, so a slot's key comes back as
            // those two words; every other binding is the address itself.
            match intrinsic {
                Intrinsic::MapKeyAt if key == Ty::Str => {
                    let pair = temps.next();
                    crate::text::w(format_args!("  %{pair} = load {{ ptr, i64 }}, ptr %{address}\n"), ir);
                    crate::text::w(format_args!("  store {{ ptr, i64 }} %{pair}, ptr %l{}\n", dest.0), ir);
                }
                _ => {
                    { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", address, dest.0), ir); };
                }
            }
        }
        // A set is this table at value width 0: the element is the key, and every
        // answer is a `bool` or a count where a map's is an option over a value.
        Intrinsic::SetNew => {
            arity(0)?;
            let elem = set_elem(item, dest_ty)?;
            let (ksize, kind) = key_shape(item, elem)?;
            // A `String` element's buffer is the table's, given back when the
            // element is replaced, removed, cleared or freed; a `&str` element
            // borrows what someone else owns and a scalar holds nothing.
            let owned = i32::from(elem_is_owned(item, elem));
            let called = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @busty_map_new(i64 noundef {}, i64 noundef 0, i64 noundef {}, i32 noundef {})\n", called, ksize, kind, owned), ir); };
            let held = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr %{}, 0\n", held, item.llvm(dest_ty), called), ir); };
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", item.llvm(dest_ty), held, dest.0), ir); };
        }
        Intrinsic::SetInsert => {
            arity(2)?;
            let (set, set_ty) = argument(0, temps, ir)?;
            let block = block_of(item, &set, set_ty, temps, ir);
            let key_ptr = key_address(item, &args[1], temps, ir)?;
            let status = temps.next();
            // The value column is zero bytes wide, so the key's own address stands
            // in for it: nothing is read from it and nothing is written.
            { crate::text::w(format_args!("  %{} = call i32 @busty_map_insert(ptr noundef %{}, ptr noundef {}, ptr noundef {}, ptr null)\n", status, block, key_ptr, key_ptr), ir); };
            let fresh = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", fresh, status), ir); };
            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", fresh, dest.0), ir); };
        }
        Intrinsic::SetContains => {
            arity(2)?;
            let (set, set_ty) = argument(0, temps, ir)?;
            let block = block_of(item, &set, set_ty, temps, ir);
            let key_ptr = key_address(item, &args[1], temps, ir)?;
            let status = temps.next();
            let flag = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_map_contains(ptr noundef %{}, ptr noundef {})\n", status, block, key_ptr), ir); };
            { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", flag, status), ir); };
            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", flag, dest.0), ir); };
        }
        Intrinsic::SetRemove => {
            arity(2)?;
            let (set, set_ty) = argument(0, temps, ir)?;
            let block = block_of(item, &set, set_ty, temps, ir);
            let key_ptr = key_address(item, &args[1], temps, ir)?;
            let status = temps.next();
            let taken = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_map_remove(ptr noundef %{}, ptr noundef {}, ptr null)\n", status, block, key_ptr), ir); };
            { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", taken, status), ir); };
            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", taken, dest.0), ir); };
        }
        Intrinsic::SetLen => {
            arity(1)?;
            let (set, set_ty) = argument(0, temps, ir)?;
            let block = block_of(item, &set, set_ty, temps, ir);
            let len = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @busty_map_len(ptr noundef %{})\n", len, block), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", len, dest.0), ir); };
        }
        Intrinsic::SetClear => {
            arity(1)?;
            let (set, set_ty) = argument(0, temps, ir)?;
            let block = block_of(item, &set, set_ty, temps, ir);
            { crate::text::w(format_args!("  call void @busty_map_clear(ptr noundef %{})\n", block), ir); };
        }
        other => return Err(format!("`{other:?}` is not a map operation")),
    }
    Ok(())
}

/// The key and the value an `Entry<K, V>` was instantiated with.
fn map_parts_entry(item: &CodegenItem<'_>, def: busty_store::DefId) -> Result<(Ty, Ty), String> {
    let row = item.builtin_row(def).filter(|row| row.kind == BuiltinKind::MapEntry);
    let Some(row) = row else {
        return Err("an entry whose type is not the prelude's `Entry`".to_owned());
    };
    match (row.args.first().copied(), row.args.get(1).copied()) {
        (Some(key), Some(value)) => Ok((key, value)),
        _ => Err("an entry instantiation with no key or no value".to_owned()),
    }
}
