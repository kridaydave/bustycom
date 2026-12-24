//! The kernel calls the prelude's declared routines stand for.
//!
//! Each [`Intrinsic`] is lowered here to the libc call it means — `open`, `read`,
//! `write`, `lseek`, `stat`, `mkdir`, `unlink`, `opendir`, `readdir` — and to the
//! value MIR asked for: a file descriptor, a byte count, a status the caller wraps
//! in a `Result`. Nothing here decides whether a call failed: that is MIR's job,
//! which reads the `-1` this layer returns and builds the error variant.
//!
//! Two conventions are load-bearing:
//!
//! - **A failing call returns `-1`.** `stat` and `mkdir` return `0` on success
//!   rather than a positive value, so their success is reported as `0` and their
//!   failure as `-1`, which is the one shape MIR tests.
//! - **`errno` is read in the block that failed.** `__errno_location()` is called
//!   immediately after the operation, with no other call between them, so the
//!   value `OsErrorKind` maps is this operation's own.

use busty_mir::{Local, Operand};
use busty_store::{IntTy, Intrinsic, Ty};

use crate::operand_ty;

use crate::{CodegenItem, TempCounter, elem_bytes, value_of};

/// The libc functions one intrinsic's emission calls. The caller declares each of
/// these exactly once, in the module that uses it.
pub fn declarations(intrinsic: Intrinsic) -> &'static [&'static str] {
    match intrinsic {
        // The `core::fmt` leaves are emitted as helpers beside the module, not
        // called through a libc symbol, and `Cell`'s two are a load and a store
        // beside their own module.
        Intrinsic::CellGet
        | Intrinsic::CellSet
        | Intrinsic::DequeNew
        | Intrinsic::DequePushBack
        | Intrinsic::DequePushFront
        | Intrinsic::DequePopBack
        | Intrinsic::DequePopFront
        | Intrinsic::DequeClear
        | Intrinsic::DequeReserve
        | Intrinsic::DequeLen
        | Intrinsic::DequeAt
        | Intrinsic::Open
        | Intrinsic::Take
        | Intrinsic::TakeString
        | Intrinsic::Append
        | Intrinsic::Flush
        | Intrinsic::Close
        | Intrinsic::Fail
        | Intrinsic::Failed
        | Intrinsic::Alternate
        | Intrinsic::SetAlternate
        | Intrinsic::PrettyIndent
        | Intrinsic::PrettyBreak
        | Intrinsic::WriteStr
        | Intrinsic::WriteInt
        | Intrinsic::WriteUint
        | Intrinsic::WriteBool
        | Intrinsic::WriteStrDebug
        | Intrinsic::WriteString
        | Intrinsic::WriteStringDebug
        | Intrinsic::WriteFloat
        | Intrinsic::WriteFloatDebug
        | Intrinsic::WriteIntSpec
        | Intrinsic::WriteUintSpec
        | Intrinsic::WriteF32Spec
        | Intrinsic::WriteF64Spec
        | Intrinsic::WriteStrSpec
        | Intrinsic::WriteBoolSpec
        | Intrinsic::WriteFloatSpec
        | Intrinsic::WriteCharSpec
        | Intrinsic::WriteCharDebug
        | Intrinsic::WritePtr
        | Intrinsic::Exit => &[],
        // The C std runtime's entry points: declared where the caller declares
        // the runtime's symbols, not through libc spellings here.
        Intrinsic::StrReplace
        | Intrinsic::CatchSet
        | Intrinsic::BTreeNew
        | Intrinsic::BTreeInsert
        | Intrinsic::BTreeGet
        | Intrinsic::BTreeContains
        | Intrinsic::BTreeRemove
        | Intrinsic::BTreeLen
        | Intrinsic::BTreeKeyAt
        | Intrinsic::BTreeValAt
        | Intrinsic::BTreeKeyTake
        | Intrinsic::BTreeValTake
        | Intrinsic::DequeTake
        | Intrinsic::BTreeSetInsert
        | Intrinsic::BTreeSetContains
        | Intrinsic::BTreeSetRemove
        | Intrinsic::BTreeClear
        | Intrinsic::BTreeBound
        | Intrinsic::BTreeReleaseBound => &["busty_str_replace", "busty_catch_set", "busty_btree_new", "busty_btree_insert", "busty_btree_get", "busty_btree_contains", "busty_btree_remove", "busty_btree_len", "busty_btree_key_at", "busty_btree_val_at", "busty_btree_take_key", "busty_btree_take_val", "busty_deque_at", "busty_btree_clear", "busty_btree_bound", "busty_btree_release_bound"],
        // Atomic leaves with no libc spelling of their own here.
        Intrinsic::CowOwned => &[],
        Intrinsic::AtomicSubUsize | Intrinsic::AtomicSubU64 | Intrinsic::AtomicSubIsize | Intrinsic::AtomicSubI64 => &[],
        Intrinsic::FsMetadata => &["stat", "llvm.memcpy", "llvm.umin"],
        Intrinsic::FsCreateDirAll => &["mkdir", "llvm.memcpy", "llvm.umin", "__errno_location"],
        Intrinsic::FsRemoveFile => &["unlink", "llvm.memcpy", "llvm.umin"],
        Intrinsic::FsWrite => &["open", "write", "close", "llvm.memcpy", "llvm.umin"],
        Intrinsic::FsReadDir => &["opendir", "llvm.memcpy", "llvm.umin"],
        Intrinsic::ReadDirClose => &["closedir"],
        Intrinsic::FileOpen | Intrinsic::FileCreate => &["open", "llvm.memcpy", "llvm.umin"],
        Intrinsic::FileRead => &["read"],
        Intrinsic::FileWrite => &["write"],
        Intrinsic::FileSeek => &["lseek"],
        // The one call a `File`'s destructor makes.
        Intrinsic::FileClose => &["close"],
        Intrinsic::MetadataLen | Intrinsic::MetadataIsFile | Intrinsic::MetadataIsDir => &[],
        Intrinsic::DirEntryFileName => &["strlen"],
        // Nothing is called: the slice is the pointer and the length as the pair
        // the destination already is.
        Intrinsic::SliceFromRawParts => &[],
        Intrinsic::ReadDirNext => &["readdir", "llvm.memcpy", "strlen", "__errno_location"],
        Intrinsic::StrFromUtf8 => &[],
        // Never called through here: MIR turns it into its slice's own pair of
        // words, the way it builds the checked sibling's payload.
        Intrinsic::StrFromUtf8Unchecked => &[],
        // `is_x86_feature_detected!`'s leaf: the C runtime's `cpuid` query, which
        // is a symbol of this build's own runtime rather than a libc one and takes
        // the feature's id.
        Intrinsic::CpuFeature => &["busty_cpu_feature"],
        // `EscapeDebug`'s escape question: the runtime's own table lookup, one
        // `unsigned int` in and one out.
        Intrinsic::EscapeKind => &["busty_escape_kind"],
        Intrinsic::EnvVar => &["getenv", "strlen"],
        Intrinsic::EnvVarOs => &["getenv", "strlen", "malloc", "llvm.memcpy"],
        Intrinsic::ArgsOs => &["malloc", "strlen", "llvm.memcpy"],
        Intrinsic::SplitNext | Intrinsic::SplitPredNext | Intrinsic::LinesNext => &[],
        // `StrCmp` clamps the `memcmp` to the shorter of the two with `llvm.umin`.
        Intrinsic::StrEq | Intrinsic::StrCmp => &["memcmp", "llvm.umin"],
        Intrinsic::StrParseInt => &[],
        // The child is one `fork` and one `execvp` behind two `pipe`s, and both
        // streams are drained by `poll` before it is reaped.
        Intrinsic::CommandNew
        | Intrinsic::CommandArg
        | Intrinsic::CommandArgs
        | Intrinsic::CommandEnv => &["malloc", "llvm.memcpy"],
        // The description's block, the program's copy and every word appended to
        // it, given back one `free` at a time.
        Intrinsic::CommandDrop => &["free"],
        Intrinsic::CommandOutput => &[
            "malloc",
            "realloc",
            "free",
            "llvm.memcpy",
            "open",
            "pipe",
            "fork",
            "dup2",
            "close",
            "read",
            "poll",
            "waitpid",
            "execvp",
            "setenv",
            "unsetenv",
            "_exit",
        ],
        Intrinsic::ExitStatusCode | Intrinsic::ExitStatusSuccess => &[],
        Intrinsic::PathExists | Intrinsic::PathIsDir | Intrinsic::PathIsFile => &["stat"],
        Intrinsic::FsCreateDir => &["mkdir"],
        Intrinsic::FsRemoveDir => &["rmdir"],
        Intrinsic::StrError => &["strerror", "strlen"],
        Intrinsic::Errno => &["__errno_location"],
        Intrinsic::CommandStdin | Intrinsic::CommandStdout | Intrinsic::CommandStderr | Intrinsic::CommandEnvRemove => &[],
        Intrinsic::CommandStatus => &[
            "malloc",
            "free",
            "llvm.memcpy",
            "open",
            "fork",
            "dup2",
            "close",
            "waitpid",
            "execvp",
            "setenv",
            "unsetenv",
            "_exit",
        ],
        Intrinsic::ProcessExit => &["exit"],
        Intrinsic::RawAlloc => &["malloc"],
        Intrinsic::RawDealloc => &["free"],
        Intrinsic::RawAllocError => &["exit"],
        Intrinsic::OsErrorKind => &["__errno_location"],
        Intrinsic::ErrorKindOf | Intrinsic::Utf8ValidUpTo => &[],
        // One `getcwd` into a stack buffer, whose bytes are copied out into the
        // path: the buffer is the process's, the string is the caller's.
        Intrinsic::CurrentDir => &["getcwd", "strlen", "malloc", "llvm.memcpy"],
        // Two blocks of the heap are the thread's: one carrying the answer's slot,
        // the shim and the environment, and the environment's copy of its own; the
        // `pthread_create` that starts it. A start that fails ends the process as
        // a panic does, because a `join` on a thread that never started would read
        // a slot nothing wrote.
        Intrinsic::ThreadStart => &["malloc", "llvm.memcpy", "pthread_create", "exit"],
        // The answer is read before either block goes back.
        Intrinsic::ThreadJoin => &["pthread_join", "free"],
        Intrinsic::ThreadSleep => &["nanosleep"],
        Intrinsic::AvailableParallelism => &["sysconf"],
        // The write is the module's own `@busty_utf8_encode` (the encoder
        // `String::push` carries) and the panic it can reach is emitted beside
        // it, so nothing here names a libc symbol.
        Intrinsic::CharEncodeUtf8 => &[],
        // The `HashMap` table's calls are the map runtime's own, declared where
        // they are emitted.
        Intrinsic::MapNew
        | Intrinsic::MapInsert
        | Intrinsic::MapGet
        | Intrinsic::MapGetMut
        | Intrinsic::MapContains
        | Intrinsic::MapRemove
        | Intrinsic::MapLen
        | Intrinsic::MapEntry
        | Intrinsic::MapOrInsert
        | Intrinsic::MapNext
        | Intrinsic::MapKeyAt
        | Intrinsic::MapValAt
        | Intrinsic::SetNew
        | Intrinsic::SetInsert
        | Intrinsic::SetContains
        | Intrinsic::SetRemove
        | Intrinsic::SetLen
        | Intrinsic::SetClear => &[],
    }
}

/// `O_RDONLY` and `O_WRONLY|O_CREAT|O_TRUNC` on every Linux target this build
/// runs on, and the file mode a created file is given (`0o666`, which `umask`
/// narrows — the same rule `fs::File::create` follows).
const O_RDONLY: i64 = 0;
const O_CREAT_TRUNC: i64 = 0o1 | 0o100 | 0o1000;
const CREATE_MODE: i64 = 0o666;
const DIR_MODE: i64 = 0o777;

/// Whether this operation fills a path or a name buffer through [`c_path`], which
/// clamps its copy with `llvm.umin`.
///
/// One list, consulted where the declarations are gathered, because an emitter that
/// calls `c_path` and a declaration table that does not know it is a module LLVM
/// refuses and the native encoder accepts — `use of undefined value
/// '@llvm.umin.i64'`. Three arms had that hole before this was written down.
pub fn uses_path_buffer(intrinsic: Intrinsic) -> bool {
    matches!(
        intrinsic,
        Intrinsic::FsMetadata
            | Intrinsic::FsCreateDirAll
            | Intrinsic::FsCreateDir
            | Intrinsic::FsRemoveDir
            | Intrinsic::FsRemoveFile
            | Intrinsic::FsWrite
            | Intrinsic::FsReadDir
            | Intrinsic::FileOpen
            | Intrinsic::FileCreate
            | Intrinsic::EnvVar
            | Intrinsic::EnvVarOs
            | Intrinsic::PathExists
            | Intrinsic::PathIsDir
            | Intrinsic::PathIsFile
    )
}

/// The stack buffer a path is copied into, NUL-terminated: `PATH_MAX` on Linux.
const PATH_BUF: u64 = 4096;

/// `_SC_NPROCESSORS_ONLN` on glibc's Linux: the count of processors that are
/// online, which is the answer `std::thread::available_parallelism` gives there.
/// It is a number rather than a name because the call is a plain `sysconf` and
/// this build carries no header to read the constant out of.
const SC_NPROCESSORS_ONLN: i32 = 84;

pub fn emit(
    item: &CodegenItem<'_>,
    intrinsic: Intrinsic,
    args: &[Operand],
    dest: Local,
    dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    match intrinsic {
        // A `core::fmt` leaf is lowered by the caller, not here: this module is
        // the kernel's own surface. `Cell`'s two are lowered there for the same
        // reason.
        Intrinsic::CellGet
        | Intrinsic::CellSet
        | Intrinsic::DequeNew
        | Intrinsic::DequePushBack
        | Intrinsic::DequePushFront
        | Intrinsic::DequePopBack
        | Intrinsic::DequePopFront
        | Intrinsic::DequeClear
        | Intrinsic::DequeReserve
        | Intrinsic::DequeLen
        | Intrinsic::DequeAt
        | Intrinsic::Open
        | Intrinsic::Take
        | Intrinsic::TakeString
        | Intrinsic::Append
        | Intrinsic::Flush
        | Intrinsic::Close
        | Intrinsic::Fail
        | Intrinsic::Failed
        | Intrinsic::Alternate
        | Intrinsic::SetAlternate
        | Intrinsic::PrettyIndent
        | Intrinsic::PrettyBreak
        | Intrinsic::WriteStr
        | Intrinsic::WriteInt
        | Intrinsic::WriteUint
        | Intrinsic::WriteBool
        | Intrinsic::WriteStrDebug
        | Intrinsic::WriteString
        | Intrinsic::WriteStringDebug
        | Intrinsic::WriteFloat
        | Intrinsic::WriteFloatDebug
        | Intrinsic::WriteIntSpec
        | Intrinsic::WriteUintSpec
        | Intrinsic::WriteF32Spec
        | Intrinsic::WriteF64Spec
        | Intrinsic::WriteStrSpec
        | Intrinsic::WriteBoolSpec
        | Intrinsic::WriteFloatSpec
        | Intrinsic::WriteCharSpec
        | Intrinsic::WriteCharDebug
        | Intrinsic::WritePtr
        | Intrinsic::Exit => Err(format!("{intrinsic:?}, which is a `core::fmt` leaf and not a kernel call")),
        Intrinsic::StrFromUtf8Unchecked => Err(format!("{intrinsic:?}, which MIR lowers to `MakeStr` and never calls")),
        Intrinsic::StrReplace
        | Intrinsic::CatchSet
        | Intrinsic::BTreeNew
        | Intrinsic::BTreeInsert
        | Intrinsic::BTreeGet
        | Intrinsic::BTreeContains
        | Intrinsic::BTreeRemove
        | Intrinsic::BTreeLen
        | Intrinsic::BTreeKeyAt
        | Intrinsic::BTreeValAt
        | Intrinsic::BTreeKeyTake
        | Intrinsic::BTreeValTake
        | Intrinsic::DequeTake
        | Intrinsic::BTreeSetInsert
        | Intrinsic::BTreeSetContains
        | Intrinsic::BTreeSetRemove
        | Intrinsic::BTreeClear
        | Intrinsic::BTreeBound
        | Intrinsic::BTreeReleaseBound
        | Intrinsic::AtomicSubUsize
        | Intrinsic::AtomicSubU64
        | Intrinsic::AtomicSubIsize
        | Intrinsic::AtomicSubI64
        | Intrinsic::CowOwned => Err(format!("{intrinsic:?}, which the caller lowers, not a kernel call")),
        // The map table's calls are `hashmap`'s, and the caller dispatches them
        // there: no map operation is a kernel call.
        Intrinsic::MapNew
        | Intrinsic::MapInsert
        | Intrinsic::MapGet
        | Intrinsic::MapGetMut
        | Intrinsic::MapContains
        | Intrinsic::MapRemove
        | Intrinsic::MapLen
        | Intrinsic::MapEntry
        | Intrinsic::MapOrInsert
        | Intrinsic::MapNext
        | Intrinsic::MapKeyAt
        | Intrinsic::MapValAt
        | Intrinsic::SetNew
        | Intrinsic::SetInsert
        | Intrinsic::SetContains
        | Intrinsic::SetRemove
        | Intrinsic::SetLen
        | Intrinsic::SetClear => Err(format!("{intrinsic:?}, which is a map operation and not a kernel call")),
        Intrinsic::FsMetadata => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let out = pointer_arg(item, args, 1, temps, ir)?;
            let scratch = temps.slot(&format!("[{} x i8]", 144));
            { crate::text::w(format_args!("  store [144 x i8] zeroinitializer, ptr %{}\n", scratch), ir); };
            let status = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @stat(ptr {}, ptr %{})\n", status, path, scratch), ir); };
            let ok = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", ok, status), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 -1\n", result, ok), ir); };
            // st_mode at 24 and st_size at 48 in glibc's `struct stat` on x86_64:
            // the two fields `Metadata` carries, copied out of the scratch buffer.
            let mode_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr [144 x i8], ptr %{}, i64 0, i64 24\n", mode_at, scratch), ir); };
            let mode = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", mode, mode_at), ir); };
            let size_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr [144 x i8], ptr %{}, i64 0, i64 48\n", size_at, scratch), ir); };
            let size = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", size, size_at), ir); };
            // The `Metadata` the call was handed is the one `stat`'s two fields are
            // copied into; its type is the reference the caller passed.
            let metadata = operand_ty(item, &args[1]).ok_or("a metadata destination with no type")?;
            let (len_slot, mode_slot) =
                (field_pointer(item, metadata, 0, &out, temps, ir)?, field_pointer(item, metadata, 1, &out, temps, ir)?);
            { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", size, len_slot), ir); };
            { crate::text::w(format_args!("  store i32 %{}, ptr {}\n", mode, mode_slot), ir); };
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsCreateDirAll => {
            // The walk needs its own writable buffer, and its length is the one
            // `c_path` clamped: the copy and the walk stop at the same bound, so a
            // path longer than the buffer is cut, never overrun.
            let (source, clamped) = c_path(item, args, 0, temps, ir)?;
            let buffer = temps.slot(&format!("[{} x i8]", PATH_BUF));
            let base = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr inbounds [{} x i8], ptr %{}, i64 0, i64 0\n", base, PATH_BUF, buffer), ir); };
            { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr {}, i64 {}, i1 false)\n", base, source, clamped), ir); };
            let end = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", end, base, clamped), ir); };
            { crate::text::w(format_args!("  store i8 0, ptr %{}\n", end), ir); };
            let len = clamped;
            // Every separator is a directory to make on the way: the path is
            // walked in place, each `/` written as a NUL and put back after its
            // prefix has been made.
            let counter = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 1, ptr %{}\n", counter), ir); };
            let head = temps.next();
            let slot = temps.next();
            let more = temps.next();
            let body = temps.next();
            let step = temps.next();
            let done = temps.next();
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", head), ir); };
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", slot, counter), ir); };
            { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, {}\n", more, slot, len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", more, body, done), ir); };
            { crate::text::w(format_args!("{}:\n", body), ir); };
            let at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 %{}\n", at, base, slot), ir); };
            let byte = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", byte, at), ir); };
            let separator = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, 47\n", separator, byte), ir); };
            let split = temps.next();
            let keep = temps.next();
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", separator, split, keep), ir); };
            { crate::text::w(format_args!("{}:\n", split), ir); };
            { crate::text::w(format_args!("  store i8 0, ptr %{}\n", at), ir); };
            { crate::text::w(format_args!("  call i32 @mkdir(ptr %{}, i32 {})\n", base, DIR_MODE), ir); };
            { crate::text::w(format_args!("  store i8 47, ptr %{}\n", at), ir); };
            { crate::text::w(format_args!("  br label %{}\n", step), ir); };
            { crate::text::w(format_args!("{}:\n", keep), ir); };
            { crate::text::w(format_args!("  br label %{}\n", step), ir); };
            { crate::text::w(format_args!("{}:\n", step), ir); };
            let next = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, slot), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", next, counter), ir); };
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", done), ir); };
            let status = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @mkdir(ptr %{}, i32 {})\n", status, base, DIR_MODE), ir); };
            // An existing directory is what `create_dir_all` promises, not a
            // failure: `EEXIST` reads as success.
            let made = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", made, status), ir); };
            let bufs = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @__errno_location()\n", bufs), ir); };
            let code = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", code, bufs), ir); };
            let exists = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 17\n", exists, code), ir); };
            let fine = temps.next();
            { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", fine, made, exists), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 -1\n", result, fine), ir); };
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsRemoveFile => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let status = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @unlink(ptr {})\n", status, path), ir); };
            let ok = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", ok, status), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 -1\n", result, ok), ir); };
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsWrite => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let (data, len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let fd = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @open(ptr {}, i32 {}, i32 {})\n", fd, path, O_CREAT_TRUNC, CREATE_MODE), ir); };
            let failed = temps.next();
            { crate::text::w(format_args!("  %{} = icmp slt i32 %{}, 0\n", failed, fd), ir); };
            let wrote = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 0, ptr %{}\n", wrote), ir); };
            // Whether the open itself failed, kept because an empty `contents` makes
            // "everything was written" true of a file that was never opened.
            let opened = temps.slot("i1");
            let holding = temps.next();
            { crate::text::w(format_args!("  %{} = xor i1 %{}, true\n", holding, failed), ir); };
            { crate::text::w(format_args!("  store i1 %{}, ptr %{}\n", holding, opened), ir); };
            let head = temps.next();
            let body = temps.next();
            let done = temps.next();
            let short = temps.next();
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", failed, short, head), ir); };
            { crate::text::w(format_args!("{}:\n", head), ir); };
            let offset = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", offset, wrote), ir); };
            let left = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, {}\n", left, offset, len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", left, body, done), ir); };
            { crate::text::w(format_args!("{}:\n", body), ir); };
            let here = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", here, data, offset), ir); };
            let rest = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 {}, %{}\n", rest, len, offset), ir); };
            let count = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @write(i32 %{}, ptr %{}, i64 %{})\n", count, fd, here, rest), ir); };
            let stalled = temps.next();
            { crate::text::w(format_args!("  %{} = icmp slt i64 %{}, 1\n", stalled, count), ir); };
            let advanced = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, %{}\n", advanced, offset, count), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", advanced, wrote), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", stalled, short, head), ir); };
            { crate::text::w(format_args!("{}:\n", done), ir); };
            { crate::text::w(format_args!("  call i32 @close(i32 %{})\n", fd), ir); };
            { crate::text::w(format_args!("  br label %{}\n", short), ir); };
            let end = temps.next();
            { crate::text::w(format_args!("{}:\n", short), ir); };
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", end, wrote), ir); };
            let complete = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, {}\n", complete, end, len), ir); };
            let was_opened = temps.next();
            { crate::text::w(format_args!("  %{} = load i1, ptr %{}\n", was_opened, opened), ir); };
            let whole = temps.next();
            { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", whole, complete, was_opened), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 -1\n", result, whole), ir); };
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsReadDir => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let handle = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @opendir(ptr {})\n", handle, path), ir); };
            let missing = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", missing, handle), ir); };
            let as_int = temps.next();
            { crate::text::w(format_args!("  %{} = ptrtoint ptr %{} to i64\n", as_int, handle), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 -1, i64 %{}\n", result, missing, as_int), ir); };
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::ReadDirClose => {
            let (handle, _) = value_of(item, &args[0].clone(), temps, ir)?;
            let dir = temps.next();
            { crate::text::w(format_args!("  %{} = inttoptr i64 {} to ptr\n", dir, handle), ir); };
            { crate::text::w(format_args!("  call i32 @closedir(ptr %{})\n", dir), ir); };
            Ok(())
        }
        Intrinsic::FileOpen | Intrinsic::FileCreate => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let flags = match intrinsic {
                Intrinsic::FileCreate => O_CREAT_TRUNC,
                _ => O_RDONLY,
            };
            let fd = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @open(ptr {}, i32 {}, i32 {})\n", fd, path, flags, CREATE_MODE), ir); };
            let wide = temps.next();
            { crate::text::w(format_args!("  %{} = sext i32 %{} to i64\n", wide, fd), ir); };
            store_raw(item, dest, dest_ty, &wide, ir);
            Ok(())
        }
        Intrinsic::FileRead | Intrinsic::FileWrite => {
            let fd = file_descriptor(item, args, temps, ir)?;
            let (data, len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let call = match intrinsic {
                Intrinsic::FileRead => "read",
                _ => "write",
            };
            let count = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @{}(i32 {}, ptr {}, i64 {})\n", count, call, fd, data, len), ir); };
            store_raw(item, dest, dest_ty, &count, ir);
            Ok(())
        }
        // `close(fd)`: the descriptor a `File` owns, given back. The argument is
        // the field itself and not a receiver — the value's glue is the only
        // caller, and it sits outside the borrow the last `read` or `write` held —
        // so the number is narrowed here rather than loaded off a `&mut self`.
        Intrinsic::FileClose => {
            let (fd, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let narrow = temps.next();
            { crate::text::w(format_args!("  %{} = trunc i64 {} to i32\n", narrow, fd), ir); };
            { crate::text::w(format_args!("  call i32 @close(i32 %{})\n", narrow), ir); };
            Ok(())
        }
        Intrinsic::FileSeek => {
            let fd = file_descriptor(item, args, temps, ir)?;
            let (offset, _) = value_of(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let (whence, _) = value_of(item, &args.get(2).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let moved = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @lseek(i32 {}, i64 {}, i32 {})\n", moved, fd, offset, whence), ir); };
            store_raw(item, dest, dest_ty, &moved, ir);
            Ok(())
        }
        Intrinsic::MetadataLen | Intrinsic::MetadataIsFile | Intrinsic::MetadataIsDir => {
            let metadata = pointer_arg(item, args, 0, temps, ir)?;
            let (slot, _) = (0u32, 0u32);
            let _ = slot;
            let field = match intrinsic {
                Intrinsic::MetadataLen => 0,
                _ => 1,
            };
            let ty = operand_ty(item, &args[0]).ok_or("a metadata value with no type")?;
            let address = field_pointer(item, ty, field, &metadata, temps, ir)?;
            let result = temps.next();
            match intrinsic {
                Intrinsic::MetadataLen => {
                    { crate::text::w(format_args!("  %{} = load i64, ptr {}\n", result, address), ir); };
                }
                _ => {
                    let mode = temps.next();
                    { crate::text::w(format_args!("  %{} = load i32, ptr {}\n", mode, address), ir); };
                    let kind = temps.next();
                    { crate::text::w(format_args!("  %{} = and i32 %{}, 61440\n", kind, mode), ir); };
                    let want = match intrinsic {
                        Intrinsic::MetadataIsFile => 32768,
                        _ => 16384,
                    };
                    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, {}\n", result, kind, want), ir); };
                }
            }
            // The destination's own width: a `u64` for the length and the `i1` a
            // `bool` is, which is what `store_raw` writes through.
            let written = match intrinsic {
                Intrinsic::MetadataLen => format!("i64 %{result}"),
                _ => format!("i1 %{result}"),
            };
            { crate::text::w(format_args!("  store {}, ptr %l{}\n", written, dest.0), ir); };
            Ok(())
        }
        // `is_x86_feature_detected!("avx2")`: one `cpuid` of the machine the
        // program runs on, answered as the `bool` the macro is. The runtime takes
        // the feature's id and answers 1 or 0, and the comparison is here rather
        // than in C because a `bool` in this build is an `i1` at the store.
        Intrinsic::CpuFeature => {
            let (feature, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let answer = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_cpu_feature(i32 {})\n", answer, feature), ir); };
            let truth = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", truth, answer), ir); };
            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", truth, dest.0), ir); };
            Ok(())
        }
        // `EscapeDebug`'s per-scalar question: `busty_escape_kind(code)` answers
        // `0`, `1` or `2` — printed, escaped, or escaped only as a first scalar —
        // and the surface reads it as the `u32` it declares.
        Intrinsic::EscapeKind => {
            let (code, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let answer = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_escape_kind(i32 {})\n", answer, code), ir); };
            { crate::text::w(format_args!("  store i32 %{}, ptr %l{}\n", answer, dest.0), ir); };
            Ok(())
        }
        // `slice::from_raw_parts(data, len)`: the value is the address the pointer
        // holds beside the length, and no word of it is read from a place. That is
        // the whole difference between this and `MakeSlice`, which takes a *place*
        // and uses its address: here the address is the operand's own value, so
        // `%l7` holding a pointer must be loaded, not pointed at. A slice built
        // from the slot instead of from what it holds is a program that prints the
        // pointer's own bytes — a wrong answer with no diagnostic, which is the
        // shape three of this campaign's silent miscompiles took.
        Intrinsic::SliceFromRawParts => {
            let pointer = args.first().ok_or("`from_raw_parts` with no pointer")?;
            let (data, data_ty) = value_of(item, pointer, temps, ir)?;
            if !matches!(data_ty, Ty::RawPtr { .. }) && !data_ty.is_reference() {
                return Err(format!("`from_raw_parts` over a {}, which carries no address", data_ty.name()));
            }
            let length = args.get(1).ok_or("`from_raw_parts` with no length")?;
            let (len, len_ty) = value_of(item, length, temps, ir)?;
            if len_ty != Ty::Int(IntTy::Usize) {
                return Err(format!("`from_raw_parts` with a length of {}, which is not a `usize`", len_ty.name()));
            }
            let with_data = temps.next();
            crate::text::w(format_args!("  %{with_data} = insertvalue {{ ptr, i64 }} undef, ptr {data}, 0\n"), ir);
            let pair = temps.next();
            crate::text::w(format_args!("  %{pair} = insertvalue {{ ptr, i64 }} %{with_data}, i64 {len}, 1\n"), ir);
            crate::text::w(format_args!("  store {{ ptr, i64 }} %{pair}, ptr %l{}\n", dest.0), ir);
            Ok(())
        }
        Intrinsic::DirEntryFileName => {
            let entry = pointer_arg(item, args, 0, temps, ir)?;
            let ty = operand_ty(item, &args[0]).ok_or("an entry with no type")?;
            let start = field_pointer(item, ty, 0, &entry, temps, ir)?;
            let length = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @strlen(ptr {})\n", length, start), ir); };
            let with_ptr = temps.next();
            ir.push_str(&format!(
                "  %{with_ptr} = insertvalue {{ ptr, i64 }} undef, ptr {start}, 0\n"
            ));
            let text = temps.next();
            ir.push_str(&format!(
                "  %{text} = insertvalue {{ ptr, i64 }} %{with_ptr}, i64 %{length}, 1\n"
            ));
            crate::text::w(format_args!("  store {{ ptr, i64 }} %{text}, ptr %l{}\n", dest.0), ir);
            Ok(())
        }
        Intrinsic::EnvVar => {
            // `getenv` returns a borrowed pointer into the environment, which is
            // static for the life of the process — the one borrowed `&str` this
            // surface hands out. A variable that is not set is an empty string
            // here: this build has no `Option` at a runtime call boundary, and a
            // build script asking for `OUT_DIR` under cargo always has one.
            let (name, _) = c_path(item, args, 0, temps, ir)?;
            let raw = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @getenv(ptr {})\n", raw, name), ir); };
            let missing = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", missing, raw), ir); };
            let start = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, ptr {}, ptr %{}\n", start, missing, name, raw), ir); };
            let measured = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @strlen(ptr %{})\n", measured, start), ir); };
            let length = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 %{}\n", length, missing, measured), ir); };
            let with_ptr = temps.next();
            crate::text::w(format_args!("  %{with_ptr} = insertvalue {{ ptr, i64 }} undef, ptr %{start}, 0\n"), ir);
            let value = temps.next();
            crate::text::w(format_args!("  %{value} = insertvalue {{ ptr, i64 }} %{with_ptr}, i64 %{length}, 1\n"), ir);
            crate::text::w(format_args!("  store {{ ptr, i64 }} %{value}, ptr %l{}\n", dest.0), ir);
            Ok(())
        }
        // `env::args_os`: the process's argument table, captured by the
        // generated `main` into `@busty_argc`/`@busty_argv` below. The
        // vector's elements point at the
        // table's own strings — nothing is copied, as `var_os` already
        // answers into the environment — so the buffer is the only
        // allocation, `argc` three-word strings of it.
        Intrinsic::ArgsOs => {
            if !matches!(dest_ty, Ty::Vec { .. }) {
                return Err(format!("`env::args` into a `{}`", dest_ty.name()));
            }
            let argc32 = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr @busty_argc\n", argc32), ir); };
            let argc = temps.next();
            { crate::text::w(format_args!("  %{} = sext i32 %{} to i64\n", argc, argc32), ir); };
            let argv = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr @busty_argv\n", argv), ir); };
            let bytes = temps.next();
            { crate::text::w(format_args!("  %{} = mul i64 %{}, 24\n", bytes, argc), ir); };
            let buf = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 %{})\n", buf, bytes), ir); };
            let idx = temps.next();
            { crate::text::w(format_args!("  %{} = alloca i64\n", idx), ir); };
            { crate::text::w(format_args!("  store i64 0, ptr %{}\n", idx), ir); };
            let (head, body, exit) = (temps.label(), temps.label(), temps.label());
            // A block starts at a terminator's branch, never by falling into a
            // label: without this the module reads under the native encoder and is
            // `expected instruction opcode` to LLVM.
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", head), ir); };
            let i = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", i, idx), ir); };
            let more = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, %{}\n", more, i, argc), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", more, body, exit), ir); };
            { crate::text::w(format_args!("{}:\n", body), ir); };
            let slot = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr ptr, ptr %{}, i64 %{}\n", slot, argv, i), ir); };
            let arg = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", arg, slot), ir); };
            let len = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @strlen(ptr %{})\n", len, arg), ir); };
            // Each word is copied into a block of its own. The table `main`
            // received belongs to the C runtime, not to the allocator, and an
            // `OsString` here is a `String`: its release is a `free` of the first
            // word, so a word that pointed at `argv` would be an invalid free the
            // moment a vector of them was dropped.
            let len_bytes = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", len_bytes, len), ir); };
            let word = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 %{})\n", word, len_bytes), ir); };
            { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr %{}, i64 %{}, i1 false)\n", word, arg, len_bytes), ir); };
            let off = temps.next();
            { crate::text::w(format_args!("  %{} = mul i64 %{}, 24\n", off, i), ir); };
            let elem = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 %{}\n", elem, buf, off), ir); };
            { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", word, elem), ir); };
            let len_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 8\n", len_at, elem), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", len, len_at), ir); };
            let cap_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 16\n", cap_at, elem), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", len_bytes, cap_at), ir); };
            let next = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, i), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", next, idx), ir); };
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", exit), ir); };
            { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", buf, dest.0), ir); };
            let len_slot = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %l{}, i64 8\n", len_slot, dest.0), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", argc, len_slot), ir); };
            let cap_slot = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %l{}, i64 16\n", cap_slot, dest.0), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", argc, cap_slot), ir); };
            Ok(())
        }
        // `env::current_dir`: one `getcwd` into a stack buffer, and the bytes
        // copied out into memory the `PathBuf` owns — one allocation, so the
        // path is the caller's and nothing points at the stack frame that read
        // it. The first byte is cleared before the call so a failed `getcwd`
        // leaves a buffer `strlen` can read; every field is then selected on the
        // call's own word, and a failure hands back the empty string a `String`
        // releases as `free(null)`. The word this returns is 0 or -1, which is
        // what the `Result` the source declared is built from.
        Intrinsic::CurrentDir => {
            // The only argument: `env::current_dir` takes none of its own, so the
            // path this fills is the first, where `fs::metadata`'s is the second.
            let out = pointer_arg(item, args, 0, temps, ir)?;
            let buffer = temps.slot(&format!("[{} x i8]", PATH_BUF));
            let base = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr inbounds [{} x i8], ptr %{}, i64 0, i64 0\n", base, PATH_BUF, buffer), ir); };
            { crate::text::w(format_args!("  store i8 0, ptr %{}\n", base), ir); };
            let status = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @getcwd(ptr %{}, i64 {})\n", status, base, PATH_BUF), ir); };
            let ok = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne ptr %{}, null\n", ok, status), ir); };
            let measured = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @strlen(ptr %{})\n", measured, base), ir); };
            let len = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 %{}, i64 0\n", len, ok, measured), ir); };
            let bytes = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", bytes, len), ir); };
            let want = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 %{}, i64 0\n", want, ok, bytes), ir); };
            let data = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 %{})\n", data, want), ir); };
            { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr %{}, i64 %{}, i1 false)\n", data, base, want), ir); };
            { crate::text::w(format_args!("  store ptr %{}, ptr {}\n", data, out), ir); };
            let len_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 8\n", len_at, out), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", len, len_at), ir); };
            let cap_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 16\n", cap_at, out), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", want, cap_at), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 -1\n", result, ok), ir); };
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        // `thread::spawn`: the closure's environment copied onto the heap, one
        // `pthread_create` on the shim, and the `JoinHandle` the two blocks make.
        // The environment is copied and not moved because the pair a closure value
        // is holds the *address* of the frame it was built in, and that frame is
        // gone by the time the thread runs.
        Intrinsic::ThreadStart => {
            let (value, ty) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let Ty::Closure(id) = ty else {
                return Err(format!("`thread::spawn` of a `{}`, which is not a closure", ty.name()));
            };
            let Some(row) = item.closures.get(id as usize) else {
                return Err(format!("a spawned closure of row {id}, which is not declared"));
            };
            let answer = row.sig.ret;
            let shim = temps.next();
            crate::text::w(format_args!("  %{shim} = extractvalue {{ ptr, ptr }} {value}, 0\n"), ir);
            let mut environment = "null".to_owned();
            if !row.captures.is_empty() {
                let source = temps.next();
                crate::text::w(format_args!("  %{source} = extractvalue {{ ptr, ptr }} {value}, 1\n"), ir);
                let bytes = crate::size_of(item, Ty::Adt(row.env));
                let copy = temps.next();
                { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 {})\n", copy, bytes), ir); };
                { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr %{}, i64 {}, i1 false)\n", copy, source, bytes), ir); };
                environment = format!("%{copy}");
            }
            // The answer's block is one byte wide at least, so a value with no
            // bytes still has an address the trampoline can store through and the
            // joining thread can give back.
            let slot_bytes = crate::size_of(item, answer).max(1);
            let slot = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 {})\n", slot, slot_bytes), ir); };
            let job = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 24)\n", job), ir); };
            { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", slot, job), ir); };
            let shim_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 8\n", shim_at, job), ir); };
            { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", shim, shim_at), ir); };
            let env_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 16\n", env_at, job), ir); };
            { crate::text::w(format_args!("  store ptr {}, ptr %{}\n", environment, env_at), ir); };
            let handle = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 0, ptr %{}\n", handle), ir); };
            let created = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @pthread_create(ptr %{}, ptr null, ptr @{}, ptr %{})\n", created, handle, crate::thread_symbol(item, id), job), ir); };
            let failed = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", failed, created), ir); };
            let (gone, alive) = (temps.label(), temps.label());
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", failed, gone, alive), ir); };
            { crate::text::w(format_args!("{}:\n  call void @exit(i32 101)\n  unreachable\n", gone), ir); };
            { crate::text::w(format_args!("{}:\n", alive), ir); };
            let tid = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", tid, handle), ir); };
            let handle_ty = item.llvm(dest_ty);
            let named = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, i64 %{}, 0\n", named, handle_ty, tid), ir); };
            let with_job = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} %{}, ptr %{}, 1\n", with_job, handle_ty, named, job), ir); };
            let with_slot = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} %{}, ptr %{}, 2\n", with_slot, handle_ty, with_job, slot), ir); };
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", handle_ty, with_slot, dest.0), ir); };
            Ok(())
        }
        // `JoinHandle::join`: wait for the thread, read the value it stored, and
        // give both blocks back. The read happens before the frees, and the value is
        // the caller's, so nothing it holds points into either block.
        Intrinsic::ThreadJoin => {
            let handle = pointer_arg(item, args, 0, temps, ir)?;
            let tid = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr {}\n", tid, handle), ir); };
            let job_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 8\n", job_at, handle), ir); };
            let job = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", job, job_at), ir); };
            let slot_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 16\n", slot_at, handle), ir); };
            let slot = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", slot, slot_at), ir); };
            let env_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 16\n", env_at, job), ir); };
            let environment = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", environment, env_at), ir); };
            { crate::text::w(format_args!("  call i32 @pthread_join(i64 %{}, ptr null)\n", tid), ir); };
            if item.llvm(dest_ty) == "void" {
                store_raw(item, dest, dest_ty, "0", ir);
            } else {
                let answered = temps.next();
                { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", answered, item.llvm(dest_ty), slot), ir); };
                store_raw(item, dest, dest_ty, &format!("%{answered}"), ir);
            }
            { crate::text::w(format_args!("  call void @free(ptr %{})\n", slot), ir); };
            // The environment's copy is a block of its own, and a closure that
            // captured nothing has none: `free(null)` is what the null it stored
            // then gets, which is no allocation at all.
            { crate::text::w(format_args!("  call void @free(ptr %{})\n", environment), ir); };
            { crate::text::w(format_args!("  call void @free(ptr %{})\n", job), ir); };
            Ok(())
        }
        // `thread::sleep`: the `Duration`'s two fields as a `timespec`, and one
        // `nanosleep`. A signal that wakes the call early leaves its remainder in
        // the request, which is what `std` reads and sleeps again for — nothing in
        // this build catches a signal, so the call either slept or it did not.
        Intrinsic::ThreadSleep => {
            let (value, ty) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let shape = item.llvm(ty);
            let seconds = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", seconds, shape, value), ir); };
            let nanos32 = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {} {}, 1\n", nanos32, shape, value), ir); };
            let nanos = temps.next();
            { crate::text::w(format_args!("  %{} = zext i32 %{} to i64\n", nanos, nanos32), ir); };
            let request = temps.slot("[2 x i64]");
            let secs_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr inbounds [2 x i64], ptr %{}, i64 0, i64 0\n", secs_at, request), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", seconds, secs_at), ir); };
            let nanos_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr inbounds [2 x i64], ptr %{}, i64 0, i64 1\n", nanos_at, request), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", nanos, nanos_at), ir); };
            { crate::text::w(format_args!("  call i32 @nanosleep(ptr %{}, ptr null)\n", request), ir); };
            store_raw(item, dest, dest_ty, "0", ir);
            Ok(())
        }
        // `available_parallelism`: `_SC_NPROCESSORS_ONLN`'s own number, and -1
        // where `sysconf` could not answer, which the `Result` reads as the error.
        Intrinsic::AvailableParallelism => {
            let count = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @sysconf(i32 {})\n", count, SC_NPROCESSORS_ONLN), ir); };
            store_raw(item, dest, dest_ty, &format!("%{count}"), ir);
            Ok(())
        }
        Intrinsic::ReadDirNext => {
            let handle = pointer_arg(item, args, 0, temps, ir)?;
            let entry = pointer_arg(item, args, 1, temps, ir)?;
            let naked = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr {}\n", naked, handle), ir); };
            let dir = temps.next();
            { crate::text::w(format_args!("  %{} = inttoptr i64 %{} to ptr\n", dir, naked), ir); };
            // `readdir` reports the end of a directory and an error the same way,
            // so `errno` is cleared first: a null with a zero `errno` is the end.
            let buffers = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @__errno_location()\n", buffers), ir); };
            { crate::text::w(format_args!("  store i32 0, ptr %{}\n", buffers), ir); };
            // `.` and `..` are not entries a directory has, by `read_dir`'s own
            // contract: rustc skips them, so this does too, before the name is
            // handed to the caller.
            let again = temps.next();
            { crate::text::w(format_args!("  br label %{}\n", again), ir); };
            { crate::text::w(format_args!("{}:\n", again), ir); };
            let found = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @readdir(ptr %{})\n", found, dir), ir); };
            let empty = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", empty, found), ir); };
            let filled_bb = temps.next();
            let end_bb = temps.next();
            let join = temps.next();
            let dot_bb = temps.next();
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, end_bb, dot_bb), ir); };
            { crate::text::w(format_args!("{}:\n", dot_bb), ir); };
            let name_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 19\n", name_at, found), ir); };
            let first_byte = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", first_byte, name_at), ir); };
            let is_dot = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, 46\n", is_dot, first_byte), ir); };
            let stop_bb = temps.next();
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", is_dot, stop_bb, filled_bb), ir); };
            { crate::text::w(format_args!("{}:\n", stop_bb), ir); };
            let second_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 1\n", second_at, name_at), ir); };
            let second_byte = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", second_byte, second_at), ir); };
            let is_dot_dot = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, 46\n", is_dot_dot, second_byte), ir); };
            let third_at = temps.next();
            let third_byte = temps.next();
            let ends = temps.next();
            let longer = temps.next();
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", is_dot_dot, third_at, ends), ir); };
            { crate::text::w(format_args!("{}:\n", third_at), ir); };
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 2\n", third_byte, name_at), ir); };
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", longer, third_byte), ir); };
            let tail = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, 0\n", tail, longer), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", tail, again, filled_bb), ir); };
            { crate::text::w(format_args!("{}:\n", ends), ir); };
            let lone = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, 0\n", lone, second_byte), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", lone, again, filled_bb), ir); };
            { crate::text::w(format_args!("{}:\n", filled_bb), ir); };
            // One entry: the name is `d_name` at offset 19 of `struct dirent`, and
            // it is copied into the entry's own buffer because `readdir` reuses its
            // own on the next call.
            let name = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 19\n", name, found), ir); };
            let ty = operand_ty(item, &args[1]).ok_or("an entry with no type")?;
            let start = field_pointer(item, ty, 0, &entry, temps, ir)?;
            let length = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @strlen(ptr %{})\n", length, name), ir); };
            let copied = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", copied, length), ir); };
            { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr {}, ptr %{}, i64 %{}, i1 false)\n", start, name, copied), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", end_bb), ir); };
            let code = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", code, buffers), ir); };
            let failed = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", failed, code), ir); };
            let ended = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i32 -1, i32 0\n", ended, failed), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", join), ir); };
            let status = temps.next();
            { crate::text::w(format_args!("  %{} = phi i32 [ 1, %{} ], [ %{}, %{} ]\n", status, filled_bb, ended, end_bb), ir); };
            { crate::text::w(format_args!("  store i32 %{}, ptr %l{}\n", status, dest.0), ir); };
            Ok(())
        }
        Intrinsic::OsErrorKind => {
            let buffers = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @__errno_location()\n", buffers), ir); };
            let code = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", code, buffers), ir); };
            let kind = kind_of_errno(&code, temps, ir, "  ");
            let narrowed = temps.next();
            { crate::text::w(format_args!("  %{} = trunc i32 {} to i8\n", narrowed, kind), ir); };
            { crate::text::w(format_args!("  store i8 %{}, ptr %l{}\n", narrowed, dest.0), ir); };
            Ok(())
        }
        Intrinsic::Utf8ValidUpTo => {
            let problem = pointer_arg(item, args, 0, temps, ir)?;
            let ty = operand_ty(item, &args[0]).ok_or("a UTF-8 error with no type")?;
            let slot = field_pointer(item, ty, 0, &problem, temps, ir)?;
            // The error keeps the validator's one word — `((valid_up_to + 1) << 3)
            // | error_len` — so the offset is the answer shifted back down.
            let packed = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr {}\n", packed, slot), ir); };
            let scaled = temps.next();
            { crate::text::w(format_args!("  %{} = ashr i64 %{}, 3\n", scaled, packed), ir); };
            let valid = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", valid, scaled), ir); };
            store_raw(item, dest, dest_ty, &valid, ir);
            Ok(())
        }
        Intrinsic::ErrorKindOf => {
            // `Error` carries the kind's own code, and `ErrorKind`'s variants are
            // declared in that order, so the kind is the code as the enum's tag.
            let error = pointer_arg(item, args, 0, temps, ir)?;
            let ty = operand_ty(item, &args[0]).ok_or("an error value with no type")?;
            let slot = field_pointer(item, ty, 0, &error, temps, ir)?;
            let code = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr {}\n", code, slot), ir); };
            let tag = temps.next();
            { crate::text::w(format_args!("  %{} = zext i8 %{} to i32\n", tag, code), ir); };
            let enum_ty = item.llvm(dest_ty);
            let made = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, i32 %{}, 0\n", made, enum_ty, tag), ir); };
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", enum_ty, made, dest.0), ir); };
            Ok(())
        }
        Intrinsic::StrFromUtf8 => {
            let (data, len) = words(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let first = utf8_prefix(&data, &len, temps, ir)?;
            store_raw(item, dest, dest_ty, &first, ir);
            Ok(())
        }
        // `c.encode_utf8(dst)`: the scalar's bytes written at the front of the
        // caller's buffer, then the pair of words over exactly the bytes the
        // encoder laid — the data address is the buffer's, the length is the
        // encoder's answer and not the buffer's. The write is the module's own
        // `@busty_utf8_encode`, the routine `String::push` already carries.
        //
        // rustc's contract asks the buffer's length first: an encoding wider than
        // the buffer panics (`encode_utf8: buffer too small`) rather than running
        // off its end, and the message is the same one for every width.
        Intrinsic::CharEncodeUtf8 => {
            let (code, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let (data, len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let width = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @busty_utf8_encode(i32 {}, ptr {})\n", width, code, data), ir); };
            let small = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ult i64 {}, %{}\n", small, len, width), ir); };
            let (pain, room) = (temps.label(), temps.label());
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", small, pain, room), ir); };
            { crate::text::w(format_args!("{}:\n  call void @busty_panic_encode()\n  unreachable\n{}:\n", pain, room), ir); };
            let pair = temps.next();
            crate::text::w(format_args!("  %{pair} = insertvalue {{ ptr, i64 }} undef, ptr {data}, 0\n"), ir);
            let view = temps.next();
            crate::text::w(format_args!("  %{view} = insertvalue {{ ptr, i64 }} %{pair}, i64 %{width}, 1\n"), ir);
            crate::text::w(format_args!("  store {{ ptr, i64 }} %{view}, ptr %l{}\n", dest.0), ir);
            Ok(())
        }
        Intrinsic::EnvVarOs => {
            // `env::var_os` answers rustc's `Option<OsString>`: the variable's
            // bytes as an `OsString` — a `String` of them — or the empty option
            // when it is not set.
            //
            // The bytes are copied. rustc's `var_os` hands back an `OsString` it
            // owns, and this build's `OsString` is a `String`: a header pointing
            // into the environment would have the value's own release call `free`
            // on the process's storage, which is an invalid free the first time a
            // drop reached it.
            let Ty::Option { .. } = dest_ty else {
                return Err(format!("`env::var_os` into a `{}`", dest_ty.name()));
            };
            let (name, _) = c_path(item, args, 0, temps, ir)?;
            let raw = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @getenv(ptr {})\n", raw, name), ir); };
            let missing = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", missing, raw), ir); };
            let start = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, ptr {}, ptr %{}\n", start, missing, name, raw), ir); };
            let measured = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @strlen(ptr %{})\n", measured, start), ir); };
            let length = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 %{}\n", length, missing, measured), ir); };
            let option = item.llvm(dest_ty);
            { crate::text::w(format_args!("  store {} zeroinitializer, ptr %l{}\n", option, dest.0), ir); };
            let (set_bb, join) = (temps.label(), temps.label());
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", missing, join, set_bb), ir); };
            { crate::text::w(format_args!("{}:\n", set_bb), ir); };
            // The copy is made here and not before the branch: a variable that is
            // not set answers `None`, and a buffer allocated for it would be the
            // one byte per miss that a program polling an optional variable leaks
            // forever.
            let owned = copy_cstr(ir, temps, &format!("%{start}"), &format!("%{length}"));
            // The tag, then the payload at the offset its alignment puts it at: one
            // byte for the tag, then the eight-byte boundary a `String`'s first
            // word needs. `size_of` and LLVM's own layout agree on that offset.
            { crate::text::w(format_args!("  store i1 1, ptr %l{}\n", dest.0), ir); };
            let payload = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %l{}, i64 8\n", payload, dest.0), ir); };
            { crate::text::w(format_args!("  store ptr {}, ptr %{}\n", owned, payload), ir); };
            let len_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 8\n", len_at, payload), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", length, len_at), ir); };
            let cap_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 16\n", cap_at, payload), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", length, cap_at), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", join), ir); };
            Ok(())
        }
        Intrinsic::SplitNext => {
            let opt = item.llvm(dest_ty);
            let reference = operand_ty(item, &args[0]).ok_or("a split iterator with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let text_at = field_pointer(item, reference, 0, &base, temps, ir)?;
            let text = load_field_word(ir, temps, &text_at, 0);
            let text_len = load_field_word(ir, temps, &text_at, 1);
            let at_at = field_pointer(item, reference, 1, &base, temps, ir)?;
            let at = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr {}\n", at, at_at), ir); };
            let sep_at = field_pointer(item, reference, 2, &base, temps, ir)?;
            let sep = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr {}\n", sep, sep_at), ir); };
            let (separator, separator_len) = utf8_separator(&sep, temps, ir);
            // The walk's own cursor, in a slot rather than a phi: the loop has
            // three entries into its head and one of them is a jump back.
            let cursor = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", at, cursor), ir); };
            let matched = temps.slot("i64");
            let (none, head, tail, probe, first, more, reached, compare, matched_step, found, step, join) = (
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
            );
            // One past the end is what the walk leaves behind once the last
            // segment has been answered; anything further is the same answer.
            let exhausted = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ugt i64 %{}, {}\n", exhausted, at, text_len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", exhausted, none, head), ir); };
            { crate::text::w(format_args!("{}:\n", none), ir); };
            { crate::text::w(format_args!("  store {} zeroinitializer, ptr %l{}\n", opt, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", head), ir); };
            let here = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", here, cursor), ir); };
            let past = temps.next();
            { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", past, here, text_len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, tail, probe), ir); };
            // A separator is a `char`'s own bytes — one to four of them — so the
            // probe first asks whether the whole sequence fits and then compares
            // it. A `&str` here is always well-formed text, so a lead byte never
            // appears inside another scalar and a sequence match can only start on
            // a boundary.
            { crate::text::w(format_args!("{}:\n", probe), ir); };
            let ends = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, {}\n", ends, here, separator_len), ir); };
            let fits = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ule i64 %{}, {}\n", fits, ends, text_len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", fits, first, step), ir); };
            { crate::text::w(format_args!("{}:\n", first), ir); };
            let first_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", first_at, text, here), ir); };
            let first_byte = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", first_byte, first_at), ir); };
            let first_want = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr {}\n", first_want, separator), ir); };
            let first_hit = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, %{}\n", first_hit, first_byte, first_want), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", first_hit, more, step), ir); };
            { crate::text::w(format_args!("{}:\n", more), ir); };
            { crate::text::w(format_args!("  store i64 1, ptr %{}\n", matched), ir); };
            { crate::text::w(format_args!("  br label %{}\n", reached), ir); };
            // Every byte of the sequence, from the second on, compared at its own
            // offset — a one-byte separator skips the loop entirely.
            { crate::text::w(format_args!("{}:\n", reached), ir); };
            let index = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", index, matched), ir); };
            let done = temps.next();
            { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", done, index, separator_len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", done, found, compare), ir); };
            { crate::text::w(format_args!("{}:\n", compare), ir); };
            let text_here = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, %{}\n", text_here, here, index), ir); };
            let text_at_here = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", text_at_here, text, text_here), ir); };
            let have = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", have, text_at_here), ir); };
            let want_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", want_at, separator, index), ir); };
            let want = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", want, want_at), ir); };
            let same = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, %{}\n", same, have, want), ir); };
            let further = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", further, index), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", same, matched_step, step), ir); };
            { crate::text::w(format_args!("{}:\n", matched_step), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", further, matched), ir); };
            { crate::text::w(format_args!("  br label %{}\n", reached), ir); };
            { crate::text::w(format_args!("{}:\n", found), ir); };
            let size = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", size, here, at), ir); };
            let after = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, {}\n", after, here, separator_len), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", after, at_at), ir); };
            let start = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", start, text, at), ir); };
            let built = option_of_str(ir, temps, &opt, &format!("%{start}"), &format!("%{size}"));
            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", opt, built, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", step), ir); };
            let forward = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", forward, here), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", forward, cursor), ir); };
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            // No separator left: the rest of the string is the last segment, and
            // the cursor is left one past the end. An input that ends in its
            // separator therefore answers one more, empty, segment — rustc's
            // answer too.
            { crate::text::w(format_args!("{}:\n", tail), ir); };
            let size = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 {}, %{}\n", size, text_len, at), ir); };
            let after = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", after, text_len), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", after, at_at), ir); };
            let start = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", start, text, at), ir); };
            let built = option_of_str(ir, temps, &opt, &format!("%{start}"), &format!("%{size}"));
            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", opt, built, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", join), ir); };
            Ok(())
        }
        Intrinsic::LinesNext => {
            // `Lines::next`: the `'\n'`-terminated segments of the walked text,
            // with a trailing `'\r'` dropped and nothing answered after a final
            // separator. The cursor only ever moves forward, and a cursor at or
            // past the end is exhausted: it sits one past the last separator it
            // consumed, so the segment after it would be empty and rustc's
            // `lines` does not answer one. The `SplitNext` walk below compares a
            // separator's own UTF-8 bytes; this one compares the one byte `'\n'`
            // is, which is why the two are separate emitters.
            let opt = item.llvm(dest_ty);
            let reference = operand_ty(item, &args[0]).ok_or("a lines iterator with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let text_at = field_pointer(item, reference, 0, &base, temps, ir)?;
            let text = load_field_word(ir, temps, &text_at, 0);
            let text_len = load_field_word(ir, temps, &text_at, 1);
            let at_at = field_pointer(item, reference, 1, &base, temps, ir)?;
            let at = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr {}\n", at, at_at), ir); };
            let cursor = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", at, cursor), ir); };
            let (none, head, more, tail, found, empty, strip, have_strip, join) = (
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
            );
            let exhausted = temps.next();
            { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", exhausted, at, text_len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", exhausted, none, head), ir); };
            { crate::text::w(format_args!("{}:\n", none), ir); };
            { crate::text::w(format_args!("  store {} zeroinitializer, ptr %l{}\n", opt, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            // The walk: one byte at a time until the text ends or the byte is a
            // newline. `here` is the cursor in its slot, so the loop has one entry
            // and one back edge.
            { crate::text::w(format_args!("{}:\n", head), ir); };
            let here = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", here, cursor), ir); };
            let past = temps.next();
            { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", past, here, text_len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, tail, found), ir); };
            { crate::text::w(format_args!("{}:\n", found), ir); };
            let byte_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", byte_at, text, here), ir); };
            let byte = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", byte, byte_at), ir); };
            let newline = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, 10\n", newline, byte), ir); };
            let step = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", step, here), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", step, cursor), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", newline, more, head), ir); };
            // A separator found: the segment is `at..here`, its cursor moving to
            // one past the separator. An empty segment — two separators in a row —
            // has no byte to strip and is answered as it stands.
            { crate::text::w(format_args!("{}:\n", more), ir); };
            let next_at = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next_at, here), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", next_at, at_at), ir); };
            let empty_segment = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, %{}\n", empty_segment, here, at), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty_segment, empty, have_strip), ir); };
            { crate::text::w(format_args!("{}:\n", have_strip), ir); };
            let last_at = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", last_at, here), ir); };
            let last_ptr = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", last_ptr, text, last_at), ir); };
            let last = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", last, last_ptr), ir); };
            let carriage = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, 13\n", carriage, last), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", carriage, strip, empty), ir); };
            { crate::text::w(format_args!("{}:\n", strip), ir); };
            let stripped = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", stripped, here), ir); };
            let start_ptr = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", start_ptr, text, at), ir); };
            let size = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", size, stripped, at), ir); };
            let built = option_of_str(ir, temps, &opt, &format!("%{start_ptr}"), &format!("%{size}"));
            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", opt, built, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", empty), ir); };
            let plain_ptr = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", plain_ptr, text, at), ir); };
            let plain_size = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", plain_size, here, at), ir); };
            let plain = option_of_str(ir, temps, &opt, &format!("%{plain_ptr}"), &format!("%{plain_size}"));
            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", opt, plain, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            // No separator left: the rest of the text is the last line, and the
            // cursor is left past the end so the next call answers `None` rather
            // than the empty segment `Split` would answer here. Nothing is
            // stripped: rustc drops a `'\r'` only from a line a `'\n'` ended, so
            // `"x\r".lines()` is the one line `"x\r"` — a carriage return with no
            // line feed after it is the line's own last byte.
            { crate::text::w(format_args!("{}:\n", tail), ir); };
            let after = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", after, text_len), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", after, at_at), ir); };
            { crate::text::w(format_args!("  br label %{}\n", empty), ir); };
            { crate::text::w(format_args!("{}:\n", join), ir); };
            Ok(())
        }
        Intrinsic::SplitPredNext => {
            // `SplitNext`'s walk with the byte compare replaced by a decoded
            // char and a call through the predicate the iterator carries: the
            // cursor only ever sits on a char boundary (it starts at 0 and
            // advances by whole chars), so the continuation bytes the decode
            // reads are inside the text whenever the lead byte is.
            let opt = item.llvm(dest_ty);
            let reference = operand_ty(item, &args[0]).ok_or("a split-by iterator with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let text_at = field_pointer(item, reference, 0, &base, temps, ir)?;
            let text = load_field_word(ir, temps, &text_at, 0);
            let text_len = load_field_word(ir, temps, &text_at, 1);
            let at_at = field_pointer(item, reference, 1, &base, temps, ir)?;
            let at = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr {}\n", at, at_at), ir); };
            let pred_at = field_pointer(item, reference, 2, &base, temps, ir)?;
            let pred = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", pred, pred_at), ir); };
            let cursor = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", at, cursor), ir); };
            let scalar_slot = temps.slot("i32");
            let len_slot = temps.slot("i32");
            let (none, head, tail, decode, call, step, found, join) = (
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
            );
            let exhausted = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ugt i64 %{}, {}\n", exhausted, at, text_len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", exhausted, none, head), ir); };
            { crate::text::w(format_args!("{}:\n", none), ir); };
            { crate::text::w(format_args!("  store {} zeroinitializer, ptr %l{}\n", opt, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", head), ir); };
            let here = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", here, cursor), ir); };
            let past = temps.next();
            { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", past, here, text_len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, tail, decode), ir); };
            { crate::text::w(format_args!("{}:\n", decode), ir); };
            emit_utf8_decode(temps, ir, &text, &format!("%{here}"), &scalar_slot, &len_slot, &call);
            { crate::text::w(format_args!("{}:\n", call), ir); };
            let scalar = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", scalar, scalar_slot), ir); };
            let clen = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", clen, len_slot), ir); };
            let hit = temps.next();
            { crate::text::w(format_args!("  %{} = call i1 %{}(i32 %{})\n", hit, pred, scalar), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", hit, found, step), ir); };
            { crate::text::w(format_args!("{}:\n", step), ir); };
            let clen64 = temps.next();
            { crate::text::w(format_args!("  %{} = zext i32 %{} to i64\n", clen64, clen), ir); };
            let further = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, %{}\n", further, here, clen64), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", further, cursor), ir); };
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", found), ir); };
            let clen64 = temps.next();
            { crate::text::w(format_args!("  %{} = zext i32 %{} to i64\n", clen64, clen), ir); };
            let size = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", size, here, at), ir); };
            let after = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, %{}\n", after, here, clen64), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", after, at_at), ir); };
            let start = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", start, text, at), ir); };
            let built = option_of_str(ir, temps, &opt, &format!("%{start}"), &format!("%{size}"));
            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", opt, built, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", tail), ir); };
            let size = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 {}, %{}\n", size, text_len, at), ir); };
            let after = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", after, text_len), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", after, at_at), ir); };
            let start = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", start, text, at), ir); };
            let built = option_of_str(ir, temps, &opt, &format!("%{start}"), &format!("%{size}"));
            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", opt, built, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", join), ir); };
            Ok(())
        }
        Intrinsic::StrEq => {
            // Two strings are equal when they are the same length and no byte
            // differs, which is `memcmp`'s answer.
            let (left, left_len) = words(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let (right, right_len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let same_len = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i64 {}, {}\n", same_len, left_len, right_len), ir); };
            let (differ, compare, join) = (temps.label(), temps.label(), temps.label());
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", same_len, compare, differ), ir); };
            { crate::text::w(format_args!("{}:\n", differ), ir); };
            store_raw(item, dest, dest_ty, "0", ir);
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", compare), ir); };
            let order = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @memcmp(ptr {}, ptr {}, i64 {})\n", order, left, right, left_len), ir); };
            let equal = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", equal, order), ir); };
            store_raw(item, dest, dest_ty, &format!("%{equal}"), ir);
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", join), ir); };
            Ok(())
        }
        Intrinsic::StrCmp => {
            // The order two strings stand in, byte for byte: `memcmp` over the
            // shorter of the two decides when they differ inside it, and otherwise
            // the shorter one is the lesser — rustc's `str`, whose `Ord` compares
            // bytes and then length.
            let (left, left_len) = words(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let (right, right_len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let short = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @llvm.umin.i64(i64 {}, i64 {})\n", short, left_len, right_len), ir); };
            let order = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @memcmp(ptr {}, ptr {}, i64 %{})\n", order, left, right, short), ir); };
            // `-1`, `0`, `1`: the sign of `memcmp` where it decided, and the sign
            // of the length difference where every byte it read was equal.
            let above = temps.next();
            { crate::text::w(format_args!("  %{} = icmp sgt i32 %{}, 0\n", above, order), ir); };
            let below = temps.next();
            { crate::text::w(format_args!("  %{} = icmp slt i32 %{}, 0\n", below, order), ir); };
            let byte_order = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 1, i64 -1\n", byte_order, above), ir); };
            let decided = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", decided, order), ir); };
            let longer = temps.next();
            { crate::text::w(format_args!("  %{} = icmp sgt i64 {}, {}\n", longer, left_len, right_len), ir); };
            let shorter = temps.next();
            { crate::text::w(format_args!("  %{} = icmp slt i64 {}, {}\n", shorter, left_len, right_len), ir); };
            let len_above = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 1, i64 0\n", len_above, longer), ir); };
            let len_below = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 -1, i64 %{}\n", len_below, shorter, len_above), ir); };
            let answer = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 %{}, i64 %{}\n", answer, decided, byte_order, len_below), ir); };
            store_raw(item, dest, dest_ty, &format!("%{answer}"), ir);
            Ok(())
        }
        Intrinsic::StrParseInt => {
            // The digits, an optional sign, and the two limits the caller passed
            // at the destination's own width. The accumulator is that width too —
            // `i64` for every type below 128 bits and `i128` for the two that are
            // not — so the limits and the value are compared as one pair of words
            // and no narrowing happens at the end. The limits are magnitudes, which
            // is why every comparison here is unsigned.
            let w = match dest_ty {
                Ty::Int(int) if int.bits() == 128 => "i128",
                _ => "i64",
            };
            let (text, text_len) = words(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let mut bound = |index: usize| -> Result<String, String> {
                let operand = args.get(index).ok_or("a parse bound that is not there")?;
                let (value, _) = value_of(item, operand, temps, ir)?;
                Ok(value)
            };
            let flag = bound(6)?;
            // The reason a failing parse failed, in rustc's own kind order: 0 an
            // empty digit string, 1 a byte that is not a digit (or a `-` on an
            // unsigned width), 2 past the positive limit, 3 past the negative one.
            // The caller reads it into the error only on the path that failed.
            let kind = bound(7)?;
            let signed = bound(1)?;
            let mut bounds = [String::new(), String::new(), String::new(), String::new()];
            for (slot, index) in bounds.iter_mut().zip(2..6) {
                *slot = bound(index)?;
            }
            drop(bound);
            let negative = temps.slot("i1");
            { crate::text::w(format_args!("  store i1 false, ptr %{}\n", negative), ir); };
            let cursor = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 0, ptr %{}\n", cursor), ir); };
            let accumulator = temps.slot(w);
            { crate::text::w(format_args!("  store {} 0, ptr %{}\n", w, accumulator), ir); };
            let (fail, sign, head, body, done, join) = (
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
                temps.label(),
            );
            // An empty string is not a number.
            let empty = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 0\n", empty, text_len), ir); };
            { crate::text::w(format_args!("  store i8 0, ptr {}\n", kind), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, fail, sign), ir); };
            { crate::text::w(format_args!("{}:\n", sign), ir); };
            let first_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 0\n", first_at, text), ir); };
            let first = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", first, first_at), ir); };
            let is_minus = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, 45\n", is_minus, first), ir); };
            let is_plus = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, 43\n", is_plus, first), ir); };
            let signed_flag = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne i64 {}, 0\n", signed_flag, signed), ir); };
            let (minus, plus, neither, dropped) = (temps.label(), temps.label(), temps.label(), temps.label());
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", is_minus, minus, dropped), ir); };
            { crate::text::w(format_args!("{}:\n", minus), ir); };
            // A `u32` has no sign to carry: `-1` is not its number.
            { crate::text::w(format_args!("  store i1 %{}, ptr %{}\n", signed_flag, negative), ir); };
            { crate::text::w(format_args!("  store i8 1, ptr {}\n", kind), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", signed_flag, plus, fail), ir); };
            { crate::text::w(format_args!("{}:\n", dropped), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", is_plus, plus, neither), ir); };
            { crate::text::w(format_args!("{}:\n", plus), ir); };
            // One character consumed, and there must be a digit after it.
            { crate::text::w(format_args!("  store i64 1, ptr %{}\n", cursor), ir); };
            let only_sign = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 1\n", only_sign, text_len), ir); };
            // A lone `-` is rustc's invalid digit, not its empty string.
            { crate::text::w(format_args!("  store i8 1, ptr {}\n", kind), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", only_sign, fail, head), ir); };
            { crate::text::w(format_args!("{}:\n", neither), ir); };
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", head), ir); };
            let here = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", here, cursor), ir); };
            let past = temps.next();
            { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", past, here, text_len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, done, body), ir); };
            { crate::text::w(format_args!("{}:\n", body), ir); };
            let byte_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", byte_at, text, here), ir); };
            let byte = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", byte, byte_at), ir); };
            let below = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ult i8 %{}, 48\n", below, byte), ir); };
            let above = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ugt i8 %{}, 57\n", above, byte), ir); };
            let notdigit = temps.next();
            { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", notdigit, below, above), ir); };
            let (digit, grow) = (temps.label(), temps.label());
            { crate::text::w(format_args!("  store i8 1, ptr {}\n", kind), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", notdigit, fail, digit), ir); };
            { crate::text::w(format_args!("{}:\n", digit), ir); };
            let widened = temps.next();
            { crate::text::w(format_args!("  %{} = zext i8 %{} to {}\n", widened, byte, w), ir); };
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = sub {} %{}, 48\n", value, w, widened), ir); };
            let held = temps.next();
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", held, w, accumulator), ir); };
            // Which pair of limits applies is the sign's answer, known now.
            let was_negative = temps.next();
            { crate::text::w(format_args!("  %{} = load i1, ptr %{}\n", was_negative, negative), ir); };
            // The pair the sign chose: a negative number's magnitude limit is
            // one larger than a positive one's, which is the whole reason both
            // pairs are passed.
            let limit_div = temps.next();
            ir.push_str(&format!(
                "  %{limit_div} = select i1 %{was_negative}, {w} {negative_div}, {w} {positive_div}\n",
                negative_div = bounds[2],
                positive_div = bounds[0]
            ));
            let limit_digit = temps.next();
            ir.push_str(&format!(
                "  %{limit_digit} = select i1 %{was_negative}, {w} {negative_digit}, {w} {positive_digit}\n",
                negative_digit = bounds[3],
                positive_digit = bounds[1]
            ));
            let over = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ugt {} %{}, %{}\n", over, w, held, limit_div), ir); };
            let level = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq {} %{}, %{}\n", level, w, held, limit_div), ir); };
            let top = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ugt {} %{}, %{}\n", top, w, value, limit_digit), ir); };
            let tipping = temps.next();
            { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", tipping, level, top), ir); };
            let too_big = temps.next();
            { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", too_big, over, tipping), ir); };
            // A magnitude past the limit is "too large" or "too small" by the sign
            // the number was read with, which is a runtime answer only here.
            let overflow_kind = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i8 3, i8 2\n", overflow_kind, was_negative), ir); };
            { crate::text::w(format_args!("  store i8 %{}, ptr {}\n", overflow_kind, kind), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", too_big, fail, grow), ir); };
            { crate::text::w(format_args!("{}:\n", grow), ir); };
            let scaled = temps.next();
            { crate::text::w(format_args!("  %{} = mul {} %{}, 10\n", scaled, w, held), ir); };
            let summed = temps.next();
            { crate::text::w(format_args!("  %{} = add {} %{}, %{}\n", summed, w, scaled, value), ir); };
            { crate::text::w(format_args!("  store {} %{}, ptr %{}\n", w, summed, accumulator), ir); };
            let advanced = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", advanced, here), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", advanced, cursor), ir); };
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", done), ir); };
            let held = temps.next();
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", held, w, accumulator), ir); };
            let was_negative = temps.next();
            { crate::text::w(format_args!("  %{} = load i1, ptr %{}\n", was_negative, negative), ir); };
            let negated = temps.next();
            { crate::text::w(format_args!("  %{} = sub {} 0, %{}\n", negated, w, held), ir); };
            let answer = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, {} %{}, {} %{}\n", answer, was_negative, w, negated, w, held), ir); };
            store_raw(item, dest, dest_ty, &format!("%{answer}"), ir);
            { crate::text::w(format_args!("  store i1 true, ptr {}\n", flag), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", fail), ir); };
            store_raw(item, dest, dest_ty, "0", ir);
            { crate::text::w(format_args!("  store i1 false, ptr {}\n", flag), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
            { crate::text::w(format_args!("{}:\n", join), ir); };
            Ok(())
        }
        Intrinsic::CommandNew => {
            // The child's description: a fixed block, laid out by offsets, with
            // the program and every word copied into memory of its own so that a
            // borrowed `&str` that dies before `output` is called cannot leave
            // the description pointing at nothing.
            let command_ty = item.llvm(dest_ty);
            let (program, program_len) = words(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let program = copy_cstr(ir, temps, &program, &program_len);
            let spec = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 {})\n", spec, SPEC_BYTES), ir); };
            store_word(ir, temps, &format!("%{spec}"), SPEC_PROGRAM, "ptr", &program);
            store_word(ir, temps, &format!("%{spec}"), SPEC_PROGRAM + 8, "i64", &program_len);
            store_word(ir, temps, &format!("%{spec}"), SPEC_ARGS_COUNT, "i64", "0");
            store_word(ir, temps, &format!("%{spec}"), SPEC_ENV_COUNT, "i64", "0");
            for stream in 0..3 {
                store_word(ir, temps, &format!("%{spec}"), SPEC_STDIO + 8 * stream, "i64", "0");
            }
            let made = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr %{}, 0\n", made, command_ty, spec), ir); };
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", command_ty, made, dest.0), ir); };
            Ok(())
        }
        Intrinsic::CommandArg => {
            let command_ty = operand_ty(item, &args[0]).ok_or("a command with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let (value, len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            // The description is behind the first word of the `Command` the
            // caller borrowed; the argument lists live in the description.
            let spec = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", spec, base), ir); };
            push_command_word(command_ty, &format!("%{spec}"), &value, &len, temps, ir)?;
            store_raw(item, dest, dest_ty, &base, ir);
            Ok(())
        }
        Intrinsic::CommandArgs => {
            let command_ty = operand_ty(item, &args[0]).ok_or("a command with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let spec = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", spec, base), ir); };
            let described = format!("%{spec}");
            let (elements, count) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            // Each element is one argument, and its slot is as wide as the element:
            // a `&str` is the pair a slice of them holds, and an `OsString` is the
            // three words of the string inside it. Both read their first two words
            // as the pointer and the length; only the stride differs.
            let list_ty = operand_ty(item, &args.get(1).cloned().unwrap_or(Operand::Unit));
            let elem = match list_ty {
                Some(Ty::Vec { elem }) => elem,
                Some(Ty::Array { elem, .. }) => elem,
                _ => return Err("a command's arguments that are not a vector or an array".to_owned()),
            };
            let slot_ty = match elem_bytes(item, elem) {
                16 => "{ ptr, i64 }",
                24 => "{ ptr, i64, i64 }",
                other => return Err(format!("a command argument of {other} bytes, whose string view is not one of the two this emits")),
            };
            let index = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 0, ptr %{}\n", index), ir); };
            let (head, body, join) = (temps.label(), temps.label(), temps.label());
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", head), ir); };
            let at = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", at, index), ir); };
            let past = temps.next();
            { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", past, at, count), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, join, body), ir); };
            { crate::text::w(format_args!("{}:\n", body), ir); };
            let slot = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr {}, i64 %{}\n", slot, slot_ty, elements, at), ir); };
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", value, slot), ir); };
            let len_at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr %{}, i32 0, i32 1\n", len_at, slot_ty, slot), ir); };
            let len = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", len, len_at), ir); };
            push_command_word(command_ty, &described, &format!("%{value}"), &format!("%{len}"), temps, ir)?;
            let advanced = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", advanced, at), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", advanced, index), ir); };
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", join), ir); };
            store_raw(item, dest, dest_ty, &base, ir);
            Ok(())
        }
        Intrinsic::CommandEnv => {
            let command_ty = operand_ty(item, &args[0]).ok_or("a command with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let spec = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", spec, base), ir); };
            let (key, key_len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let (value, value_len) = words(item, &args.get(2).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            push_command_pair(ir, temps, command_ty, &format!("%{spec}"), &key, &key_len, &value, &value_len)?;
            store_raw(item, dest, dest_ty, &base, ir);
            Ok(())
        }
        Intrinsic::CommandOutput => {
            let output_ty = operand_ty(item, &args[1]).ok_or("an output destination with no type")?;
            let output = pointer_arg(item, args, 1, temps, ir)?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            emit_command_output(ir, temps, item, output_ty, &output, &base, dest)
        }
        // `Command`'s description given back, word by word: the program's own copy,
        // every argument's copy, every environment key and value, and then the
        // block the description lives in. The value's destructor is the only
        // caller, so the pointer arrives as an argument rather than being loaded
        // out of a receiver the glue still holds.
        Intrinsic::CommandDrop => {
            let (spec, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let program = load_word(ir, temps, &spec, SPEC_PROGRAM, "ptr");
            { crate::text::w(format_args!("  call void @free(ptr {})\n", program), ir); };
            // An argument record is `{ ptr, i64 }` and an environment record is
            // `{ ptr, i64, ptr, i64 }` — the key and, for a removal, a null value.
            free_command_list(ir, temps, &spec, SPEC_ARGS_COUNT, 16, SPEC_ARGS, &[0]);
            free_command_list(ir, temps, &spec, SPEC_ENV_COUNT, 32, SPEC_ENV, &[0, 16]);
            { crate::text::w(format_args!("  call void @free(ptr {})\n", spec), ir); };
            Ok(())
        }
        // `Path::exists`, `is_dir` and `is_file`: one `stat`, then the answer
        // rustc's `Metadata` reads off it. A failed `stat` is `false` in all three,
        // which is rustc's answer for a path that is not there.
        Intrinsic::PathExists | Intrinsic::PathIsDir | Intrinsic::PathIsFile => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let scratch = temps.slot("[144 x i8]");
            { crate::text::w(format_args!("  store [144 x i8] zeroinitializer, ptr %{}\n", scratch), ir); };
            let status = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @stat(ptr {}, ptr %{})\n", status, path, scratch), ir); };
            let found = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", found, status), ir); };
            let answer = match intrinsic {
                Intrinsic::PathExists => found,
                kind => {
                    // `st_mode` at 24, `S_IFMT` as the mask and `S_IFDIR`/`S_IFREG`
                    // as the bits, in glibc's `struct stat` on x86_64 — the same
                    // offsets `FsMetadata` reads its own two fields at.
                    let mode_at = temps.next();
                    { crate::text::w(format_args!("  %{} = getelementptr [144 x i8], ptr %{}, i64 0, i64 24\n", mode_at, scratch), ir); };
                    let mode = temps.next();
                    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", mode, mode_at), ir); };
                    let masked = temps.next();
                    { crate::text::w(format_args!("  %{} = and i32 %{}, 61440\n", masked, mode), ir); };
                    let wanted = temps.next();
                    let bits = match kind {
                        Intrinsic::PathIsDir => 16384,
                        _ => 32768,
                    };
                    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, {}\n", wanted, masked, bits), ir); };
                    let both = temps.next();
                    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", both, found, wanted), ir); };
                    both
                }
            };
            store_raw(item, dest, dest_ty, &format!("%{answer}"), ir);
            Ok(())
        }
        // `Command::stdin/stdout/stderr(Stdio)`: one word of the description, and
        // the same `&mut Command` back. The stream is the method — which intrinsic
        // was reached — and the mode is the `Stdio` value's own tag, whose three
        // variants are declared in that order.
        Intrinsic::CommandStdin | Intrinsic::CommandStdout | Intrinsic::CommandStderr => {
            let stream: i64 = match intrinsic {
                Intrinsic::CommandStdin => 0,
                Intrinsic::CommandStdout => 1,
                _ => 2,
            };
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let spec = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", spec, base), ir); };
            let (value, stdio_ty) = value_of(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let declared = item.llvm(stdio_ty);
            let tag = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", tag, declared, value), ir); };
            let mode = temps.next();
            { crate::text::w(format_args!("  %{} = zext i32 %{} to i64\n", mode, tag), ir); };
            let at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", at, spec, SPEC_STDIO + 8 * stream), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", mode, at), ir); };
            store_raw(item, dest, dest_ty, &base, ir);
            Ok(())
        }
        // `Command::env_remove(key)`: the pair whose value pointer is null is the
        // child's own "remove this variable" marker.
        Intrinsic::CommandEnvRemove => {
            let command_ty = operand_ty(item, &args[0]).ok_or("a command with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let spec = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", spec, base), ir); };
            let (key, key_len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            push_command_removal(ir, temps, command_ty, &format!("%{spec}"), &key, &key_len)?;
            store_raw(item, dest, dest_ty, &base, ir);
            Ok(())
        }
        Intrinsic::CommandStatus => {
            let status_at = pointer_arg(item, args, 1, temps, ir)?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            emit_command_status(ir, temps, item, &status_at, &base, dest)
        }
        // `process::exit(code)`: rustc flushes its own streams first; every
        // `println!` here writes its sink out when the statement ends, so there is
        // nothing buffered to lose.
        Intrinsic::ProcessExit => {
            let (code, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            { crate::text::w(format_args!("  call void @exit(i32 {})\n", code), ir); };
            ir.push_str("  unreachable\n");
            Ok(())
        }
        // `alloc::alloc::alloc(size)`: one `malloc`, and a null answer the caller
        // reports through `handle_alloc_error`.
        Intrinsic::RawAlloc => {
            let (size, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let block = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 {})\n", block, size), ir); };
            store_raw(item, dest, dest_ty, &format!("%{block}"), ir);
            Ok(())
        }
        // `alloc::alloc::dealloc(ptr)`: one `free`.
        Intrinsic::RawDealloc => {
            let (pointer, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            { crate::text::w(format_args!("  call void @free(ptr {})\n", pointer), ir); };
            Ok(())
        }
        // `handle_alloc_error`: rustc aborts; the status a panic leaves (101) is
        // what a caller's shell sees here.
        Intrinsic::RawAllocError => {
            ir.push_str("  call void @exit(i32 101)\n  unreachable\n");
            Ok(())
        }
        // `fs::create_dir`: one `mkdir` — an existing directory is a failure, which
        // is rustc's contract for `create_dir` and the opposite of `create_dir_all`'s.
        Intrinsic::FsCreateDir => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let status = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @mkdir(ptr {}, i32 {})\n", status, path, DIR_MODE), ir); };
            let ok = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", ok, status), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 -1\n", result, ok), ir); };
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        // `fs::remove_dir`: one `rmdir`, and the kernel refuses a directory that
        // still holds entries — which is what `remove_dir_all` empties first.
        Intrinsic::FsRemoveDir => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let status = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @rmdir(ptr {})\n", status, path), ir); };
            let ok = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", ok, status), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 -1\n", result, ok), ir); };
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        // The number the failing call left in `errno`, beside the kind
        // `OsErrorKind` maps it to: `io::Error::raw_os_error` reads it.
        Intrinsic::Errno => {
            let buffers = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @__errno_location()\n", buffers), ir); };
            let code = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", code, buffers), ir); };
            { crate::text::w(format_args!("  store i32 %{}, ptr %l{}\n", code, dest.0), ir); };
            Ok(())
        }
        // The C library's text for an `errno`, which is the `message:` an
        // `io::Error`'s `Display` prints.
        Intrinsic::StrError => {
            let (raw, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let text = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @strerror(i32 {})\n", text, raw), ir); };
            let len = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @strlen(ptr %{})\n", len, text), ir); };
            let data = temps.next();
            crate::text::w(format_args!("  %{data} = insertvalue {{ ptr, i64 }} zeroinitializer, ptr %{text}, 0\n"), ir);
            let full = temps.next();
            crate::text::w(format_args!("  %{full} = insertvalue {{ ptr, i64 }} %{data}, i64 %{len}, 1\n"), ir);
            store_raw(item, dest, dest_ty, &full, ir);
            Ok(())
        }
        Intrinsic::ExitStatusCode => {
            let opt = item.llvm(dest_ty);
            let (exited, code) = exit_status_words(item, args, temps, ir)?;
            // `{ i1, i32 }`: the code, or nothing at all when a signal ended the
            // child — which is rustc's answer for the same status.
            let tagged = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} zeroinitializer, i1 {}, 0\n", tagged, opt, exited), ir); };
            let full = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} %{}, i32 {}, 1\n", full, opt, tagged, code), ir); };
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", opt, full, dest.0), ir); };
            Ok(())
        }
        Intrinsic::ExitStatusSuccess => {
            let (exited, code) = exit_status_words(item, args, temps, ir)?;
            let clean = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 {}, 0\n", clean, code), ir); };
            let fine = temps.next();
            { crate::text::w(format_args!("  %{} = and i1 {}, %{}\n", fine, exited, clean), ir); };
            store_raw(item, dest, dest_ty, &format!("%{fine}"), ir);
            Ok(())
        }
    }
}

/// The errno a call may have left, as the kind code `io::Error` carries: one code
/// per kind the prelude declares, in the order it declares them.
fn kind_of_errno(code: &str, temps: &mut TempCounter, ir: &mut String, pad: &str) -> String {
    let mut current = "6".to_owned();
    for (errno, kind) in [(17, "2"), (13, "1"), (2, "0"), (21, "3"), (20, "4"), (22, "5"), (39, "7")] {
        let hit = temps.next();
        { crate::text::w(format_args!("{}%{} = icmp eq i32 %{}, {}\n", pad, hit, code, errno), ir); };
        let selected = temps.next();
        { crate::text::w(format_args!("{}%{} = select i1 %{}, i32 {}, i32 {}\n", pad, selected, hit, kind, current), ir); };
        current = format!("%{selected}");
    }
    current
}

/// A path argument, copied into a NUL-terminated buffer of its own: the kernel
/// wants a C string and a `&str` carries no terminator.
fn c_path(
    item: &CodegenItem<'_>,
    args: &[Operand],
    index: usize,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, String), String> {
    let (data, len) = words(item, &args.get(index).cloned().unwrap_or(Operand::Unit), temps, ir)?;
    let buffer = temps.slot(&format!("[{} x i8]", PATH_BUF));
    let base = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds [{} x i8], ptr %{}, i64 0, i64 0\n", base, PATH_BUF, buffer), ir); };
    // A path longer than the buffer is cut to fit rather than copied past its end:
    // the copy length is clamped, so the kernel is handed a shorter path and
    // answers `ENOENT`, which the caller reads as an error like any other.
    let copy = temps.next();
    { crate::text::w(format_args!("  %{} = call i64 @llvm.umin.i64(i64 {}, i64 {})\n", copy, len, PATH_BUF - 1), ir); };
    { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr {}, i64 %{}, i1 false)\n", base, data, copy), ir); };
    let end = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 %{}\n", end, base, copy), ir); };
    { crate::text::w(format_args!("  store i8 0, ptr %{}\n", end), ir); };
    // The clamped length is what a caller may copy or walk: the raw one belongs to
    // the caller's own argument, not to this buffer.
    let _ = len;
    Ok((format!("%{base}"), format!("%{copy}")))
}

/// A `&str` as `printf`'s `%.*s` takes it: a length and a pointer. Printing by
/// length rather than to the first NUL is what makes a string that is a window on
/// somebody else's buffer safe — `str::from_utf8` hands back a view of bytes whose
/// end is a length, not a terminator.
pub fn str_print_args(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let (data, len) = words(item, operand, temps, ir)?;
    let width = match len.parse::<i64>() {
        Ok(value) => format!("{value}"),
        Err(_) => {
            let narrow = temps.next();
            { crate::text::w(format_args!("  %{} = trunc i64 {} to i32\n", narrow, len), ir); };
            format!("%{narrow}")
        }
    };
    Ok(format!("i32 {width}, ptr {data}"))
}

/// Decode the `char` at byte offset `here` of the UTF-8 text `text`, which must
/// be a char boundary and below the text's length: `scalar_slot` receives the
/// scalar and `len_slot` how many bytes it took, and control goes to
/// `call_label`. The scalar and its width are assembled in slots because four
/// branches reach the call — a phi per branch is the alternative.
///
/// `text` is an SSA name with its `%`; `here` is an offset operand, so either a
/// loaded temp (`%12`) or the constant zero.
pub(crate) fn emit_utf8_decode(
    temps: &mut TempCounter,
    ir: &mut String,
    text: &str,
    here: &str,
    scalar_slot: &str,
    len_slot: &str,
    call_label: &str,
) {
    let b0p = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 {}\n", b0p, text, here), ir); };
    let b0 = temps.next();
    { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", b0, b0p), ir); };
    let b0z = temps.next();
    { crate::text::w(format_args!("  %{} = zext i8 %{} to i32\n", b0z, b0), ir); };
    let is_one = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i32 %{}, 128\n", is_one, b0z), ir); };
    let (one, two, three, four, two_body, three_body) =
        (temps.label(), temps.label(), temps.label(), temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", is_one, one, two), ir); };
    { crate::text::w(format_args!("{}:\n", two), ir); };
    let is_two = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i32 %{}, 224\n", is_two, b0z), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", is_two, two_body, three), ir); };
    { crate::text::w(format_args!("{}:\n", three), ir); };
    let is_three = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i32 %{}, 240\n", is_three, b0z), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", is_three, three_body, four), ir); };
    macro_rules! assemble {
        ($width:expr, $shift:expr, $bits:expr) => {{
            let masked = temps.next();
            { crate::text::w(format_args!("  %{} = and i32 %{}, {}\n", masked, b0z, $bits), ir); };
            let mut acc = temps.next();
            { crate::text::w(format_args!("  %{} = shl i32 %{}, {}\n", acc, masked, $shift), ir); };
            for off in 1..$width {
                let at = temps.next();
                { crate::text::w(format_args!("  %{} = add i64 {}, {}\n", at, here, off), ir); };
                let ptr = temps.next();
                { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", ptr, text, at), ir); };
                let raw = temps.next();
                { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", raw, ptr), ir); };
                let part = temps.next();
                { crate::text::w(format_args!("  %{} = zext i8 %{} to i32\n", part, raw), ir); };
                let part_masked = temps.next();
                { crate::text::w(format_args!("  %{} = and i32 %{}, 63\n", part_masked, part), ir); };
                let part_shifted = temps.next();
                let part_shift = ($width - 1 - off as i32) * 6;
                { crate::text::w(format_args!("  %{} = shl i32 %{}, {}\n", part_shifted, part_masked, part_shift), ir); };
                let joined = temps.next();
                { crate::text::w(format_args!("  %{} = or i32 %{}, %{}\n", joined, acc, part_shifted), ir); };
                acc = joined;
            }
            { crate::text::w(format_args!("  store i32 %{}, ptr %{}\n", acc, scalar_slot), ir); };
            { crate::text::w(format_args!("  store i32 {}, ptr %{}\n", $width, len_slot), ir); };
            { crate::text::w(format_args!("  br label %{}\n", call_label), ir); };
        }};
    }
    { crate::text::w(format_args!("{}:\n", two_body), ir); };
    assemble!(2, 6, 31);
    { crate::text::w(format_args!("{}:\n", three_body), ir); };
    assemble!(3, 12, 15);
    { crate::text::w(format_args!("{}:\n", four), ir); };
    assemble!(4, 18, 7);
    { crate::text::w(format_args!("{}:\n", one), ir); };
    { crate::text::w(format_args!("  store i32 %{}, ptr %{}\n", b0z, scalar_slot), ir); };
    { crate::text::w(format_args!("  store i32 1, ptr %{}\n", len_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", call_label), ir); };
}

/// The two words of a `&str` or a `&[u8]`: where its bytes start and how many
/// there are.
fn words(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, String), String> {
    match operand {
        Operand::Str(index) => {
            let text = item.mir.literals.get(*index as usize).ok_or_else(|| format!("a string literal {index}, which is not in the table"))?;
            let data = temps.next();
            ir.push_str(&format!(
                "  %{data} = extractvalue {{ ptr, i64 }} {{ ptr {}, i64 {} }}, 0\n",
                super::literal_label(item, *index)?,
                text.bytes.len()
            ));
            Ok((format!("%{data}"), text.bytes.len().to_string()))
        }
        Operand::Copy(local) => {
            let pointer = temps.next();
            ir.push_str(&format!(
                "  %{pointer} = getelementptr {{ ptr, i64 }}, ptr %l{}, i32 0, i32 0\n",
                local.0
            ));
            let data = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", data, pointer), ir); };
            let len_at = temps.next();
            ir.push_str(&format!(
                "  %{len_at} = getelementptr {{ ptr, i64 }}, ptr %l{}, i32 0, i32 1\n",
                local.0
            ));
            let len = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", len, len_at), ir); };
            Ok((format!("%{data}"), format!("%{len}")))
        }
        other => {
            let (value, _) = value_of(item, other, temps, ir)?;
            let slot = temps.slot("{ ptr, i64 }");
            crate::text::w(format_args!("  store {{ ptr, i64 }} {value}, ptr %{slot}\n"), ir);
            let pointer = temps.next();
            crate::text::w(format_args!("  %{pointer} = getelementptr {{ ptr, i64 }}, ptr %{slot}, i32 0, i32 0\n"), ir);
            let data = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", data, pointer), ir); };
            let len_at = temps.next();
            crate::text::w(format_args!("  %{len_at} = getelementptr {{ ptr, i64 }}, ptr %{slot}, i32 0, i32 1\n"), ir);
            let len = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", len, len_at), ir); };
            Ok((format!("%{data}"), format!("%{len}")))
        }
    }
}

/// A `&T` argument, as the pointer it is.
fn pointer_arg(
    item: &CodegenItem<'_>,
    args: &[Operand],
    index: usize,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let (value, _) = value_of(item, &args.get(index).cloned().unwrap_or(Operand::Unit), temps, ir)?;
    Ok(value)
}

/// The address of one field of the ADT a reference points at.
fn field_pointer(
    item: &CodegenItem<'_>,
    reference: Ty,
    field: u32,
    pointer: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let Ty::Ref { def, .. } = reference else {
        return Err(format!("a field of a `{}`, which is not a reference", reference.name()));
    };
    let pointee = Ty::Adt(def);
    let struct_ty = item.llvm(pointee);
    if struct_ty == "void" {
        return Err("a field of a zero-sized value".to_owned());
    }
    let slot = item.layout(def).and_then(|layout| layout.llvm_index(0, field, item.layouts, item.tuples, item.pointees)).unwrap_or(field);
    let address = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 {}\n", address, struct_ty, pointer, slot), ir); };
    Ok(format!("%{address}"))
}

/// The file descriptor a `&File` (or a `&ReadDir`) holds: its first field.
fn file_descriptor(
    item: &CodegenItem<'_>,
    args: &[Operand],
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let pointer = pointer_arg(item, args, 0, temps, ir)?;
    let ty = operand_ty(item, &args[0]).ok_or("a file handle with no type")?;
    let address = field_pointer(item, ty, 0, &pointer, temps, ir)?;
    let fd = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr {}\n", fd, address), ir); };
    Ok(format!("%{fd}"))
}

/// A `char` separator's own UTF-8 bytes, laid in a four-byte frame slot, and how
/// many of them there are: `split` breaks between whole chars, so the walk
/// compares the sequence the scalar encodes rather than one byte — `"aéb".split
/// ('é')` is two parts, and a byte compare would answer three.
fn utf8_separator(sep: &str, temps: &mut TempCounter, ir: &mut String) -> (String, String) {
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = alloca [4 x i8]\n", buffer), ir); };
    let lead_bits = temps.next();
    { crate::text::w(format_args!("  %{} = ashr i32 %{}, 18\n", lead_bits, sep), ir); };
    let third = temps.next();
    { crate::text::w(format_args!("  %{} = ashr i32 %{}, 12\n", third, sep), ir); };
    let third_bits = temps.next();
    { crate::text::w(format_args!("  %{} = and i32 %{}, 63\n", third_bits, third), ir); };
    let second = temps.next();
    { crate::text::w(format_args!("  %{} = ashr i32 %{}, 6\n", second, sep), ir); };
    let second_bits = temps.next();
    { crate::text::w(format_args!("  %{} = and i32 %{}, 63\n", second_bits, second), ir); };
    let last_bits = temps.next();
    { crate::text::w(format_args!("  %{} = and i32 %{}, 63\n", last_bits, sep), ir); };
    let ascii = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i32 %{}, 128\n", ascii, sep), ir); };
    let two = temps.next();
    { crate::text::w(format_args!("  %{} = icmp slt i32 %{}, 2048\n", two, sep), ir); };
    let three = temps.next();
    { crate::text::w(format_args!("  %{} = icmp slt i32 %{}, 65536\n", three, sep), ir); };
    // The lead byte each width carries, picked from the width itself: `0xxxxxxx`
    // for one byte, `110xxxxx`/`1110xxxx`/`11110xxx` above it.
    let lead_two = temps.next();
    { crate::text::w(format_args!("  %{} = or i32 %{}, 192\n", lead_two, second_bits), ir); };
    let lead_three = temps.next();
    { crate::text::w(format_args!("  %{} = or i32 %{}, 224\n", lead_three, third_bits), ir); };
    let lead_four = temps.next();
    { crate::text::w(format_args!("  %{} = or i32 %{}, 240\n", lead_four, lead_bits), ir); };
    let wide_lead = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i32 %{}, i32 %{}\n", wide_lead, three, lead_three, lead_four), ir); };
    let narrower = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i32 %{}, i32 %{}\n", narrower, two, lead_two, wide_lead), ir); };
    let lead = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i32 %{}, i32 %{}\n", lead, ascii, sep, narrower), ir); };
    let lead_byte = temps.next();
    { crate::text::w(format_args!("  %{} = trunc i32 %{} to i8\n", lead_byte, lead), ir); };
    { crate::text::w(format_args!("  store i8 %{}, ptr %{}\n", lead_byte, buffer), ir); };
    // The second byte is the last one for a two-byte sequence, the middle one for
    // three and the first payload byte for four; the third is the last one for
    // three and the middle one for four; the fourth is always last.
    let inside = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i32 %{}, i32 %{}\n", inside, three, second_bits, third_bits), ir); };
    let early = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i32 %{}, i32 %{}\n", early, two, last_bits, inside), ir); };
    let second_byte = temps.next();
    { crate::text::w(format_args!("  %{} = or i32 %{}, 128\n", second_byte, early), ir); };
    let second_slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 1\n", second_slot, buffer), ir); };
    let second_narrow = temps.next();
    { crate::text::w(format_args!("  %{} = trunc i32 %{} to i8\n", second_narrow, second_byte), ir); };
    { crate::text::w(format_args!("  store i8 %{}, ptr %{}\n", second_narrow, second_slot), ir); };
    let late = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i32 %{}, i32 %{}\n", late, three, last_bits, second_bits), ir); };
    let third_byte = temps.next();
    { crate::text::w(format_args!("  %{} = or i32 %{}, 128\n", third_byte, late), ir); };
    let third_slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 2\n", third_slot, buffer), ir); };
    let third_narrow = temps.next();
    { crate::text::w(format_args!("  %{} = trunc i32 %{} to i8\n", third_narrow, third_byte), ir); };
    { crate::text::w(format_args!("  store i8 %{}, ptr %{}\n", third_narrow, third_slot), ir); };
    let fourth_byte = temps.next();
    { crate::text::w(format_args!("  %{} = or i32 %{}, 128\n", fourth_byte, last_bits), ir); };
    let fourth_slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 3\n", fourth_slot, buffer), ir); };
    let fourth_narrow = temps.next();
    { crate::text::w(format_args!("  %{} = trunc i32 %{} to i8\n", fourth_narrow, fourth_byte), ir); };
    { crate::text::w(format_args!("  store i8 %{}, ptr %{}\n", fourth_narrow, fourth_slot), ir); };
    let width3 = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 3, i64 4\n", width3, three), ir); };
    let width2 = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 2, i64 %{}\n", width2, two, width3), ir); };
    let width = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 1, i64 %{}\n", width, ascii, width2), ir); };
    (format!("%{buffer}"), format!("%{width}"))
}

/// The UTF-8 check: `0` for a well-formed byte string, and otherwise the two
/// numbers an `Utf8Error` carries packed into one word,
/// `((valid_up_to + 1) << 3) | error_len` — `valid_up_to` is the offset of the
/// first byte that starts nothing valid, and `error_len` is `0` when the input
/// ended inside a sequence that was well-formed so far, and `n` when the
/// sequence's `n`th byte is the first that cannot belong to it (which is the
/// `Option<usize>` rustc's `Utf8Error::error_len` answers, `None` for the `0`).
///
/// The walk is rustc's own (`core::str::validations`): a lead byte picks the
/// width of the sequence *and* the range its second byte must fall in, and that
/// pair is what separates text from a byte string a structural check would call
/// text — an overlong form (`E0 80 80`), a surrogate half (`ED A0 80`) and a
/// scalar past `U+10FFFF` (`F4 90 80 80`) are each well-shaped and each decodes
/// to a different scalar than the bytes spell. The pair check runs before the
/// third byte is read, because rustc reports `error_len = 1` for `E0 80 28`
/// (the pair is invalid) where the same bytes read left to right would blame
/// the third.
fn utf8_prefix(data: &str, len: &str, temps: &mut TempCounter, ir: &mut String) -> Result<String, String> {
    let index = temps.slot("i64");
    let sequence = temps.slot("i64");
    let lead = temps.slot("i32");
    let width = temps.slot("i32");
    let owed = temps.slot("i32");
    let cursor = temps.slot("i64");
    { crate::text::w(format_args!("  store i64 0, ptr %{}\n", index), ir); };
    let head = temps.next();
    let body = temps.next();
    let next_byte = temps.next();
    let check = temps.next();
    let read = temps.next();
    let pair = temps.next();
    let step = temps.next();
    let advance = temps.next();
    let fail_lead = temps.next();
    let fail_byte = temps.next();
    let fail_pair = temps.next();
    let incomplete = temps.next();
    let done = temps.next();
    let end = temps.next();
    { crate::text::w(format_args!("  br label %{}\n", head), ir); };

    { crate::text::w(format_args!("{}:\n", head), ir); };
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", at, index), ir); };
    let more = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, {}\n", more, at, len), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", more, body, done), ir); };

    // The lead byte's width: 1 below 0x80, 2 for C2..=DF, 3 for E0..=EF, 4 for
    // F0..=F4, and nothing else — C0 and C1 are the two-byte encodings of ASCII
    // (overlong), and F5..=FD start scalars past U+10FFFF.
    { crate::text::w(format_args!("{}:\n", body), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", at, sequence), ir); };
    let here = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", here, data, at), ir); };
    let raw_lead = temps.next();
    { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", raw_lead, here), ir); };
    let b0 = temps.next();
    { crate::text::w(format_args!("  %{} = zext i8 %{} to i32\n", b0, raw_lead), ir); };
    { crate::text::w(format_args!("  store i32 %{}, ptr %{}\n", b0, lead), ir); };
    let ascii = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i32 %{}, 128\n", ascii, b0), ir); };
    let ge2 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i32 %{}, 194\n", ge2, b0), ir); };
    let le2 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ule i32 %{}, 223\n", le2, b0), ir); };
    let is2 = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", is2, ge2, le2), ir); };
    let ge3 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i32 %{}, 224\n", ge3, b0), ir); };
    let le3 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ule i32 %{}, 239\n", le3, b0), ir); };
    let is3 = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", is3, ge3, le3), ir); };
    let ge4 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i32 %{}, 240\n", ge4, b0), ir); };
    let le4 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ule i32 %{}, 244\n", le4, b0), ir); };
    let is4 = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", is4, ge4, le4), ir); };
    let w2 = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i32 2, i32 0\n", w2, is2), ir); };
    let w3 = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i32 3, i32 %{}\n", w3, is3, w2), ir); };
    let w4 = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i32 4, i32 %{}\n", w4, is4, w3), ir); };
    let w = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i32 1, i32 %{}\n", w, ascii, w4), ir); };
    { crate::text::w(format_args!("  store i32 %{}, ptr %{}\n", w, width), ir); };
    let leadless = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", leadless, w), ir); };
    let start = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", start, at), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", start, cursor), ir); };
    let left = temps.next();
    { crate::text::w(format_args!("  %{} = sub i32 %{}, 1\n", left, w), ir); };
    { crate::text::w(format_args!("  store i32 %{}, ptr %{}\n", left, owed), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", leadless, fail_lead, next_byte), ir); };

    { crate::text::w(format_args!("{}:\n", next_byte), ir); };
    let owing = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", owing, owed), ir); };
    let wants = temps.next();
    { crate::text::w(format_args!("  %{} = icmp sgt i32 %{}, 0\n", wants, owing), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", wants, check, advance), ir); };

    { crate::text::w(format_args!("{}:\n", check), ir); };
    let cur = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", cur, cursor), ir); };
    let past = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", past, cur, len), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, incomplete, read), ir); };

    { crate::text::w(format_args!("{}:\n", read), ir); };
    let address = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", address, data, cur), ir); };
    let raw_next = temps.next();
    { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", raw_next, address), ir); };
    let nb = temps.next();
    { crate::text::w(format_args!("  %{} = zext i8 %{} to i32\n", nb, raw_next), ir); };
    let top = temps.next();
    { crate::text::w(format_args!("  %{} = and i32 %{}, 192\n", top, nb), ir); };
    let continuation = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 128\n", continuation, top), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", continuation, pair, fail_byte), ir); };

    // The second byte of a three- or four-byte sequence carries the pair rule
    // that no later byte can repair: `E0` must be followed by `A0..=BF` (below it
    // is an overlong form), `ED` by `80..=9F` (above it is a surrogate), `F0` by
    // `90..=BF` (below it is an overlong form) and `F4` by `80..=8F` (above it is
    // past U+10FFFF). Every other second byte in a sequence is 0x80..=0xBF.
    { crate::text::w(format_args!("{}:\n", pair), ir); };
    let seq = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", seq, sequence), ir); };
    let second_at = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", second_at, seq), ir); };
    let second = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, %{}\n", second, cur, second_at), ir); };
    let wide = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", wide, width), ir); };
    let three_or_four = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i32 %{}, 3\n", three_or_four, wide), ir); };
    let tested = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", tested, second, three_or_four), ir); };
    let rule = temps.next();
    let checked = temps.next();
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", tested, rule, step), ir); };

    { crate::text::w(format_args!("{}:\n", rule), ir); };
    let lead_again = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", lead_again, lead), ir); };
    // E0 A0..=BF, ED 80..=9F
    let e0 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 224\n", e0, lead_again), ir); };
    let below_a0 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i32 %{}, 160\n", below_a0, nb), ir); };
    let e0_bad = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", e0_bad, e0, below_a0), ir); };
    let ed = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 237\n", ed, lead_again), ir); };
    let above_9f = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ugt i32 %{}, 159\n", above_9f, nb), ir); };
    let ed_bad = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", ed_bad, ed, above_9f), ir); };
    // F0 90..=BF, F4 80..=8F
    let f0 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 240\n", f0, lead_again), ir); };
    let below_90 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i32 %{}, 144\n", below_90, nb), ir); };
    let f0_bad = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", f0_bad, f0, below_90), ir); };
    let f4 = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 244\n", f4, lead_again), ir); };
    let above_8f = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ugt i32 %{}, 143\n", above_8f, nb), ir); };
    let f4_bad = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", f4_bad, f4, above_8f), ir); };
    let bad_three = temps.next();
    { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", bad_three, e0_bad, ed_bad), ir); };
    let bad_four = temps.next();
    { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", bad_four, f0_bad, f4_bad), ir); };
    { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", checked, bad_three, bad_four), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", checked, fail_pair, step), ir); };

    { crate::text::w(format_args!("{}:\n", step), ir); };
    let fewer = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", fewer, owed), ir); };
    let reduced = temps.next();
    { crate::text::w(format_args!("  %{} = sub i32 %{}, 1\n", reduced, fewer), ir); };
    { crate::text::w(format_args!("  store i32 %{}, ptr %{}\n", reduced, owed), ir); };
    let following = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", following, cur), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", following, cursor), ir); };
    { crate::text::w(format_args!("  br label %{}\n", next_byte), ir); };

    { crate::text::w(format_args!("{}:\n", advance), ir); };
    let span = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", span, width), ir); };
    let widened = temps.next();
    { crate::text::w(format_args!("  %{} = sext i32 %{} to i64\n", widened, span), ir); };
    let forward = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, %{}\n", forward, at, widened), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", forward, index), ir); };
    { crate::text::w(format_args!("  br label %{}\n", head), ir); };

    // Each failure answers `((valid_up_to + 1) << 3) | error_len` from the
    // sequence's own start, so the walk's cursor never has to be undone.
    let answer = temps.next();
    { crate::text::w(format_args!("{}:\n", fail_lead), ir); };
    let lead_word = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", lead_word, sequence), ir); };
    let lead_answer = packed_answer(&lead_word, "1", temps, ir);
    { crate::text::w(format_args!("  br label %{}\n", end), ir); };

    { crate::text::w(format_args!("{}:\n", fail_pair), ir); };
    let pair_word = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", pair_word, sequence), ir); };
    let pair_answer = packed_answer(&pair_word, "1", temps, ir);
    { crate::text::w(format_args!("  br label %{}\n", end), ir); };

    { crate::text::w(format_args!("{}:\n", fail_byte), ir); };
    let byte_word = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", byte_word, sequence), ir); };
    let offset = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", offset, cur, byte_word), ir); };
    let byte_answer = packed_answer(&byte_word, &format!("%{offset}"), temps, ir);
    { crate::text::w(format_args!("  br label %{}\n", end), ir); };

    { crate::text::w(format_args!("{}:\n", incomplete), ir); };
    let short_word = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", short_word, sequence), ir); };
    let short_answer = packed_answer(&short_word, "0", temps, ir);
    { crate::text::w(format_args!("  br label %{}\n", end), ir); };

    { crate::text::w(format_args!("{}:\n", done), ir); };
    { crate::text::w(format_args!("  br label %{}\n", end), ir); };

    { crate::text::w(format_args!("{}:\n", end), ir); };
    { crate::text::w(format_args!("  %{} = phi i64 [ %{}, %{} ], [ %{}, %{} ], [ %{}, %{} ], [ %{}, %{} ], [ 0, %{} ]\n", answer, lead_answer, fail_lead, pair_answer, fail_pair, byte_answer, fail_byte, short_answer, incomplete, done), ir); };
    Ok(format!("%{answer}"))
}

/// The packed `Utf8Error` word for a failure whose sequence starts at
/// `valid_up_to` (`%sequence`): `((valid_up_to + 1) << 3) | error_len`. The
/// `+ 1` keeps a failure at offset 0 from reading as the success `0`.
fn packed_answer(valid_up_to: &str, error_len: &str, temps: &mut TempCounter, ir: &mut String) -> String {
    let ended = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", ended, valid_up_to), ir); };
    let shifted = temps.next();
    { crate::text::w(format_args!("  %{} = shl i64 %{}, 3\n", shifted, ended), ir); };
    let answer = temps.next();
    { crate::text::w(format_args!("  %{} = or i64 %{}, {}\n", answer, shifted, error_len), ir); };
    answer
}
/// The raw value into the destination local, at the width the MIR asked for.
fn store_raw(item: &CodegenItem<'_>, dest: Local, dest_ty: Ty, value: &str, ir: &mut String) {
    if item.llvm(dest_ty) == "void" {
        return;
    }
    // A temporary's name is written without its sigil where it is minted, and with
    // one where it is read; this is the one place that decides which.
    let named = match value.chars().next() {
        Some('%') | Some('@') | Some('-') | Some('0'..='9') => value.to_owned(),
        _ => format!("%{value}"),
    };
    { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", item.llvm(dest_ty), named, dest.0), ir); };
}


/// An `Option<&str>` value built from the two words of a segment.
///
/// The option *is* that pair: its `None` is the null data word, a pattern no
/// reference has, so nothing sits beside the pointer and the length.
fn option_of_str(ir: &mut String, temps: &mut TempCounter, option: &str, data: &str, len: &str) -> String {
    let pair = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} zeroinitializer, ptr {}, 0\n", pair, option, data), ir); };
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} %{}, i64 {}, 1\n", full, option, pair, len), ir); };
    format!("%{full}")
}

/// One word of a `{ ptr, i64 }` field: `0` is the pointer, `1` the length.
fn load_field_word(ir: &mut String, temps: &mut TempCounter, address: &str, index: i32) -> String {
    let word_at = temps.next();
    ir.push_str(&format!(
        "  %{word_at} = getelementptr inbounds {{ ptr, i64 }}, ptr {address}, i32 0, i32 {index}\n"
    ));
    let ty = match index {
        0 => "ptr",
        _ => "i64",
    };
    let word = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", word, ty, word_at), ir); };
    format!("%{word}")
}

/// A copy of one `&str` with a NUL after it: what `execvp` and `setenv` take.
/// The description keeps these for as long as the command lives, so a borrow the
/// caller made cannot be left dangling by its own end.
fn copy_cstr(ir: &mut String, temps: &mut TempCounter, data: &str, len: &str) -> String {
    let room = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", room, len), ir); };
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 %{})\n", buffer, room), ir); };
    { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr {}, i64 {}, i1 false)\n", buffer, data, len), ir); };
    let end = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", end, buffer, len), ir); };
    { crate::text::w(format_args!("  store i8 0, ptr %{}\n", end), ir); };
    format!("%{buffer}")
}

/// One word of the command's description, by its offset in the block.
fn store_word(ir: &mut String, temps: &mut TempCounter, base: &str, offset: i64, ty: &str, value: &str) {
    let address = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr {}, i64 {}\n", address, base, offset), ir); };
    { crate::text::w(format_args!("  store {} {}, ptr %{}\n", ty, value, address), ir); };
}

fn load_word(ir: &mut String, temps: &mut TempCounter, base: &str, offset: i64, ty: &str) -> String {
    let address = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr {}, i64 {}\n", address, base, offset), ir); };
    let word = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", word, ty, address), ir); };
    format!("%{word}")
}

/// Append one `&str` to the description's argument list. A program with more
/// arguments than the block has room for keeps the ones that fitted: the bound
/// is `MAX_ARGS` and the corpus README names it, as it names the array bound.
fn push_command_word(
    _command_ty: Ty,
    base: &str,
    data: &str,
    len: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    push_command_slot(ir, temps, base, data, len)
}

/// One environment pair: the key and the value, each copied with a NUL after it
/// because `setenv` takes C strings.
fn push_command_pair(
    ir: &mut String,
    temps: &mut TempCounter,
    command_ty: Ty,
    base: &str,
    key: &str,
    key_len: &str,
    value: &str,
    value_len: &str,
) -> Result<(), String> {
    let _ = command_ty;
    let count = load_word(ir, temps, base, SPEC_ENV_COUNT, "i64");
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 {}, {}\n", full, count, MAX_ENV), ir); };
    let (skip, body, join) = (temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", full, skip, body), ir); };
    { crate::text::w(format_args!("{}:\n", body), ir); };
    let key = copy_cstr(ir, temps, key, key_len);
    let value = copy_cstr(ir, temps, value, value_len);
    let offset = temps.next();
    { crate::text::w(format_args!("  %{} = mul i64 {}, 32\n", offset, count), ir); };
    let record = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", record, base, offset), ir); };
    let slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", slot, record, SPEC_ENV), ir); };
    let key_at = temps.next();
    crate::text::w(format_args!("  %{key_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 0\n"), ir);
    { crate::text::w(format_args!("  store ptr {}, ptr %{}\n", key, key_at), ir); };
    let key_len_at = temps.next();
    crate::text::w(format_args!("  %{key_len_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 1\n"), ir);
    { crate::text::w(format_args!("  store i64 {}, ptr %{}\n", key_len, key_len_at), ir); };
    let value_at = temps.next();
    crate::text::w(format_args!("  %{value_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 2\n"), ir);
    { crate::text::w(format_args!("  store ptr {}, ptr %{}\n", value, value_at), ir); };
    let value_len_at = temps.next();
    crate::text::w(format_args!("  %{value_len_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 3\n"), ir);
    { crate::text::w(format_args!("  store i64 {}, ptr %{}\n", value_len, value_len_at), ir); };
    let advanced = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", advanced, count), ir); };
    store_word(ir, temps, base, SPEC_ENV_COUNT, "i64", &format!("%{advanced}"));
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", skip), ir); };
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", join), ir); };
    Ok(())
}

/// Give back every word one of the description's lists holds: the count it
/// records, then one `free` per copied word in every record before it. A word that
/// is null is a removal — `env_remove` records a null value against a live key —
/// and `free(null)` is no allocation at all, so the removal's own key still goes
/// back and nothing else is asked for.
fn free_command_list(
    ir: &mut String,
    temps: &mut TempCounter,
    spec: &str,
    count_at: i64,
    stride: i64,
    first_at: i64,
    words: &[i64],
) {
    let count = load_word(ir, temps, spec, count_at, "i64");
    let index = temps.slot("i64");
    { crate::text::w(format_args!("  store i64 0, ptr %{}\n", index), ir); };
    let (head, body, join) = (temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br label %{}\n", head), ir); };
    { crate::text::w(format_args!("{}:\n", head), ir); };
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", at, index), ir); };
    let past = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", past, at, count), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, join, body), ir); };
    { crate::text::w(format_args!("{}:\n", body), ir); };
    let offset = temps.next();
    { crate::text::w(format_args!("  %{} = mul i64 %{}, {}\n", offset, at, stride), ir); };
    let record = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", record, spec, offset), ir); };
    for word in words {
        let word_at = temps.next();
        { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", word_at, record, first_at + word), ir); };
        let held = temps.next();
        { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", held, word_at), ir); };
        { crate::text::w(format_args!("  call void @free(ptr %{})\n", held), ir); };
    }
    let advanced = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", advanced, at), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", advanced, index), ir); };
    { crate::text::w(format_args!("  br label %{}\n", head), ir); };
    { crate::text::w(format_args!("{}:\n", join), ir); };
}

/// One argument into the description's argument list, if it has room.
fn push_command_slot(    ir: &mut String,
    temps: &mut TempCounter,
    base: &str,
    data: &str,
    len: &str,
) -> Result<(), String> {
    let count = load_word(ir, temps, base, SPEC_ARGS_COUNT, "i64");
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 {}, {}\n", full, count, MAX_ARGS), ir); };
    let (skip, body, join) = (temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", full, skip, body), ir); };
    { crate::text::w(format_args!("{}:\n", body), ir); };
    let copied = copy_cstr(ir, temps, data, len);
    let offset = temps.next();
    { crate::text::w(format_args!("  %{} = mul i64 {}, 16\n", offset, count), ir); };
    let record = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", record, base, offset), ir); };
    let slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", slot, record, SPEC_ARGS), ir); };
    let pointer_at = temps.next();
    crate::text::w(format_args!("  %{pointer_at} = getelementptr inbounds {{ ptr, i64 }}, ptr %{slot}, i32 0, i32 0\n"), ir);
    { crate::text::w(format_args!("  store ptr {}, ptr %{}\n", copied, pointer_at), ir); };
    let length_at = temps.next();
    crate::text::w(format_args!("  %{length_at} = getelementptr inbounds {{ ptr, i64 }}, ptr %{slot}, i32 0, i32 1\n"), ir);
    { crate::text::w(format_args!("  store i64 {}, ptr %{}\n", len, length_at), ir); };
    let advanced = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", advanced, count), ir); };
    store_word(ir, temps, base, SPEC_ARGS_COUNT, "i64", &format!("%{advanced}"));
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", skip), ir); };
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", join), ir); };
    Ok(())
}

/// The argument vector `execvp` takes: the program, then every word the
/// description holds, then a null.
fn build_argv(ir: &mut String, temps: &mut TempCounter, spec: &str, program: &str, count: &str) -> String {
    let words = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 {}, 2\n", words, count), ir); };
    let bytes = temps.next();
    { crate::text::w(format_args!("  %{} = mul i64 %{}, 8\n", bytes, words), ir); };
    let argv = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 %{})\n", argv, bytes), ir); };
    { crate::text::w(format_args!("  store ptr {}, ptr %{}\n", program, argv), ir); };
    let index = temps.slot("i64");
    { crate::text::w(format_args!("  store i64 0, ptr %{}\n", index), ir); };
    let (copy_head, copy_body, copy_done) = (temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br label %{}\n", copy_head), ir); };
    { crate::text::w(format_args!("{}:\n", copy_head), ir); };
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", at, index), ir); };
    let past = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", past, at, count), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, copy_done, copy_body), ir); };
    { crate::text::w(format_args!("{}:\n", copy_body), ir); };
    let slot = temps.next();
    { crate::text::w(format_args!("  %{} = mul i64 %{}, 16\n", slot, at), ir); };
    let record = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", record, spec, slot), ir); };
    let word_at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", word_at, record, SPEC_ARGS), ir); };
    let word = temps.next();
    { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", word, word_at), ir); };
    let target = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", target, at), ir); };
    let target_at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr ptr, ptr %{}, i64 %{}\n", target_at, argv, target), ir); };
    { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", word, target_at), ir); };
    let advanced = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", advanced, at), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", advanced, index), ir); };
    { crate::text::w(format_args!("  br label %{}\n", copy_head), ir); };
    { crate::text::w(format_args!("{}:\n", copy_done), ir); };
    let tail = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", tail, count), ir); };
    let tail_at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr ptr, ptr %{}, i64 %{}\n", tail_at, argv, tail), ir); };
    { crate::text::w(format_args!("  store ptr null, ptr %{}\n", tail_at), ir); };
    format!("%{argv}")
}

/// The child's own environment: every pair the description holds is set, and a
/// pair whose value pointer is null is removed instead — which is what
/// `Command::env_remove` records.
fn write_child_env(ir: &mut String, temps: &mut TempCounter, spec: &str, env_count: &str) {
    let env_index = temps.slot("i64");
    { crate::text::w(format_args!("  store i64 0, ptr %{}\n", env_index), ir); };
    let (env_head, env_body, env_done, env_remove, env_join) =
        (temps.label(), temps.label(), temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br label %{}\n", env_head), ir); };
    { crate::text::w(format_args!("{}:\n", env_head), ir); };
    let env_at = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", env_at, env_index), ir); };
    let env_past = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", env_past, env_at, env_count), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", env_past, env_done, env_body), ir); };
    { crate::text::w(format_args!("{}:\n", env_body), ir); };
    let env_offset = temps.next();
    { crate::text::w(format_args!("  %{} = mul i64 %{}, 32\n", env_offset, env_at), ir); };
    let env_record = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", env_record, spec, env_offset), ir); };
    let env_slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", env_slot, env_record, SPEC_ENV), ir); };
    let key = temps.next();
    { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", key, env_slot), ir); };
    let value_at = temps.next();
    crate::text::w(format_args!("  %{value_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{env_slot}, i32 0, i32 2\n"), ir);
    let value = temps.next();
    { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", value, value_at), ir); };
    let removal = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", removal, value), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", removal, env_remove, env_join), ir); };
    { crate::text::w(format_args!("{}:\n", env_remove), ir); };
    { crate::text::w(format_args!("  call i32 @unsetenv(ptr %{})\n", key), ir); };
    let removed = temps.next();
    { crate::text::w(format_args!("  br label %{}\n", removed), ir); };
    { crate::text::w(format_args!("{}:\n", removed), ir); };
    let (env_set, env_next) = (temps.label(), temps.label());
    { crate::text::w(format_args!("  br label %{}\n", env_next), ir); };
    { crate::text::w(format_args!("{}:\n", env_join), ir); };
    { crate::text::w(format_args!("  br label %{}\n", env_set), ir); };
    { crate::text::w(format_args!("{}:\n", env_set), ir); };
    { crate::text::w(format_args!("  call i32 @setenv(ptr %{}, ptr %{}, i32 1)\n", key, value), ir); };
    { crate::text::w(format_args!("  br label %{}\n", env_next), ir); };
    { crate::text::w(format_args!("{}:\n", env_next), ir); };
    let env_advanced = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", env_advanced, env_at), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", env_advanced, env_index), ir); };
    { crate::text::w(format_args!("  br label %{}\n", env_head), ir); };
    { crate::text::w(format_args!("{}:\n", env_done), ir); };
}

/// One removal in the description's environment list: the key, and a null value,
/// which the child reads as `unsetenv`.
fn push_command_removal(
    ir: &mut String,
    temps: &mut TempCounter,
    _command_ty: Ty,
    base: &str,
    key: &str,
    key_len: &str,
) -> Result<(), String> {
    let count = load_word(ir, temps, base, SPEC_ENV_COUNT, "i64");
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 {}, {}\n", full, count, MAX_ENV), ir); };
    let (skip, body, join) = (temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", full, skip, body), ir); };
    { crate::text::w(format_args!("{}:\n", body), ir); };
    let key = copy_cstr(ir, temps, key, key_len);
    let offset = temps.next();
    { crate::text::w(format_args!("  %{} = mul i64 {}, 32\n", offset, count), ir); };
    let record = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", record, base, offset), ir); };
    let slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", slot, record, SPEC_ENV), ir); };
    let key_at = temps.next();
    crate::text::w(format_args!("  %{key_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 0\n"), ir);
    { crate::text::w(format_args!("  store ptr {}, ptr %{}\n", key, key_at), ir); };
    let key_len_at = temps.next();
    crate::text::w(format_args!("  %{key_len_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 1\n"), ir);
    { crate::text::w(format_args!("  store i64 {}, ptr %{}\n", key_len, key_len_at), ir); };
    let value_at = temps.next();
    crate::text::w(format_args!("  %{value_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 2\n"), ir);
    { crate::text::w(format_args!("  store ptr null, ptr %{}\n", value_at), ir); };
    let value_len_at = temps.next();
    crate::text::w(format_args!("  %{value_len_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 3\n"), ir);
    { crate::text::w(format_args!("  store i64 0, ptr %{}\n", value_len_at), ir); };
    let advanced = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", advanced, count), ir); };
    store_word(ir, temps, base, SPEC_ENV_COUNT, "i64", &format!("%{advanced}"));
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", skip), ir); };
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", join), ir); };
    Ok(())
}

/// Where one stream's mode sends the child's file descriptor: inheriting leaves
/// the descriptor alone, `null` opens `/dev/null` over it, and `piped` — which has
/// no reader here in `status` — is `/dev/null` too. rustc keeps a pipe open for
/// the lifetime of the `Child` and drops it on `wait`; a child that writes more
/// than a pipe's buffer blocks there and finishes here. That divergence is named
/// in `compiler/corpus/README.md`.
fn redirect_stream(
    ir: &mut String,
    temps: &mut TempCounter,
    spec: &str,
    stream: i64,
    descriptor: i32,
) -> Result<(), String> {
    let mode = load_word(ir, temps, spec, SPEC_STDIO + 8 * stream, "i64");
    let inherited = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 0\n", inherited, mode), ir); };
    let (skip, open_bb, join) = (temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", inherited, skip, open_bb), ir); };
    { crate::text::w(format_args!("{}:\n", open_bb), ir); };
    let null_fd = open_dev_null(ir, temps);
    { crate::text::w(format_args!("  call i32 @dup2(i32 {}, i32 {})\n", null_fd, descriptor), ir); };
    { crate::text::w(format_args!("  call i32 @close(i32 {})\n", null_fd), ir); };
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", skip), ir); };
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", join), ir); };
    Ok(())
}

/// `/dev/null`, opened for reading: the descriptor a `null()` stream and an
/// `output` call's stdin are both pointed at.
fn open_dev_null(ir: &mut String, temps: &mut TempCounter) -> String {
    let devnull = temps.slot("[10 x i8]");
    let devnull_at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds [10 x i8], ptr %{}, i64 0, i64 0\n", devnull_at, devnull), ir); };
    { crate::text::w(format_args!("  store i64 7815273878500238383, ptr %{}\n", devnull_at), ir); };
    let devnull_tail = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 8\n", devnull_tail, devnull_at), ir); };
    { crate::text::w(format_args!("  store i16 108, ptr %{}\n", devnull_tail), ir); };
    let null_fd = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @open(ptr %{}, i32 0, i32 0)\n", null_fd, devnull_at), ir); };
    format!("%{null_fd}")
}

/// `Command::status`: `fork`, one `execvp` in the child behind the three stream
/// modes the description records, and `waitpid` in the parent. Nothing is read,
/// which is the whole difference from `output`: a `piped()` stream has no reader
/// here, and a `null()` one goes to `/dev/null`.
fn emit_command_status(
    ir: &mut String,
    temps: &mut TempCounter,
    item: &CodegenItem<'_>,
    status: &str,
    command: &str,
    dest: Local,
) -> Result<(), String> {
    let spec = temps.next();
    { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", spec, command), ir); };
    let prog = load_word(ir, temps, &format!("%{spec}"), SPEC_PROGRAM, "ptr");
    let count = load_word(ir, temps, &format!("%{spec}"), SPEC_ARGS_COUNT, "i64");
    let env_count = load_word(ir, temps, &format!("%{spec}"), SPEC_ENV_COUNT, "i64");
    let argv = build_argv(ir, temps, &format!("%{spec}"), &prog, &count);

    let (fail, forked, child, parent, end) =
        (temps.label(), temps.label(), temps.label(), temps.label(), temps.label());
    let pid = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @fork()\n", pid), ir); };
    let no_child = temps.next();
    { crate::text::w(format_args!("  %{} = icmp slt i32 %{}, 0\n", no_child, pid), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", no_child, fail, forked), ir); };

    { crate::text::w(format_args!("{}:\n", fail), ir); };
    // The vector was built before the fork, so a fork that failed hands it back
    // here as well as on the parent's own path.
    { crate::text::w(format_args!("  call void @free(ptr {})\n", argv), ir); };
    store_raw(item, dest, Ty::Int(IntTy::I64), "-1", ir);
    { crate::text::w(format_args!("  br label %{}\n", end), ir); };

    { crate::text::w(format_args!("{}:\n", forked), ir); };
    let is_child = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", is_child, pid), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", is_child, child, parent), ir); };

    { crate::text::w(format_args!("{}:\n", child), ir); };
    for (stream, descriptor) in [(0i64, 0i32), (1, 1), (2, 2)] {
        redirect_stream(ir, temps, &format!("%{spec}"), stream, descriptor)?;
    }
    write_child_env(ir, temps, &format!("%{spec}"), &env_count);
    { crate::text::w(format_args!("  call i32 @execvp(ptr {}, ptr {})\n", prog, argv), ir); };
    { crate::text::w(format_args!("  call void @_exit(i32 127)\n"), ir); };
    { crate::text::w(format_args!("  unreachable\n"), ir); };

    { crate::text::w(format_args!("{}:\n", parent), ir); };
    let waited = temps.slot("i32");
    { crate::text::w(format_args!("  call i32 @waitpid(i32 %{}, ptr %{}, i32 0)\n", pid, waited), ir); };
    let reported = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", reported, waited), ir); };
    let raw_at = temps.next();
    crate::text::w(format_args!("  %{raw_at} = getelementptr inbounds {{ i32 }}, ptr {status}, i32 0, i32 0\n"), ir);
    { crate::text::w(format_args!("  store i32 %{}, ptr %{}\n", reported, raw_at), ir); };
    // The vector `execvp` was handed is the parent's own block: the child's copy
    // went with the image it replaced, and this one is nobody's once the child is
    // reaped. Without this every `status` call leaked the vector it built.
    { crate::text::w(format_args!("  call void @free(ptr {})\n", argv), ir); };
    store_raw(item, dest, Ty::Int(IntTy::I64), "0", ir);
    { crate::text::w(format_args!("  br label %{}\n", end), ir); };
    { crate::text::w(format_args!("{}:\n", end), ir); };
    Ok(())
}

// The child's description, by offset: the program's two words, the argument
// list's count and its words, the environment's count and its pairs. The block is
// one allocation because it is filled before it is read and freed with the
// process.
const SPEC_PROGRAM: i64 = 0;
const SPEC_ARGS_COUNT: i64 = 16;
const SPEC_ARGS: i64 = 24;
const MAX_ARGS: i64 = 64;
const SPEC_ENV_COUNT: i64 = SPEC_ARGS + MAX_ARGS * 16;
const SPEC_ENV: i64 = SPEC_ENV_COUNT + 8;
const MAX_ENV: i64 = 16;
/// The three stream modes, at `SPEC_STDIO + 8 * fd`: `0` inherit, `1` piped, `2`
/// null. A word rather than a byte because every other field of the description is
/// one, and a mixed width would be an alignment question for no gain.
const SPEC_STDIO: i64 = SPEC_ENV + MAX_ENV * 32;
const SPEC_BYTES: i64 = SPEC_STDIO + 24;

/// How much a pipe's buffer starts at, and the room one `read` needs: the buffer
/// doubles before a read that would not fit.
const PIPE_CHUNK: i64 = 8192;

/// `Command::output`: two pipes, a `fork`, an `execvp` in the child, both streams
/// drained until each end is closed, and the child reaped. The `Output` is filled
/// in place — its three fields are the caller's own — and the answer is `0` for a
/// child that ran, which is the marker MIR turns into `Ok`.
///
/// What this deliberately does not do: nothing is inherited but the environment,
/// stdin is the parent's, and a child that cannot be executed exits 127 rather
/// than reporting the failure to `output`. That last one is the divergence the
/// prelude's own docs state.
fn emit_command_output(
    ir: &mut String,
    temps: &mut TempCounter,
    item: &CodegenItem<'_>,
    output_ty: Ty,
    output: &str,
    command: &str,
    dest: Local,
) -> Result<(), String> {
    let spec = temps.next();
    { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", spec, command), ir); };
    let program = load_word(ir, temps, &format!("%{spec}"), SPEC_PROGRAM, "ptr");
    let count = load_word(ir, temps, &format!("%{spec}"), SPEC_ARGS_COUNT, "i64");
    let env_count = load_word(ir, temps, &format!("%{spec}"), SPEC_ENV_COUNT, "i64");

    let argv = build_argv(ir, temps, &format!("%{spec}"), &program, &count);

    let out_pipe = temps.slot("[2 x i32]");
    let err_pipe = temps.slot("[2 x i32]");
    let made_out = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @pipe(ptr %{})\n", made_out, out_pipe), ir); };
    let made_err = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @pipe(ptr %{})\n", made_err, err_pipe), ir); };
    let out_failed = temps.next();
    { crate::text::w(format_args!("  %{} = icmp slt i32 %{}, 0\n", out_failed, made_out), ir); };
    let err_failed = temps.next();
    { crate::text::w(format_args!("  %{} = icmp slt i32 %{}, 0\n", err_failed, made_err), ir); };
    let no_pipes = temps.next();
    { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", no_pipes, out_failed, err_failed), ir); };

    let (fail, forking, forked, child, parent, end) = (
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
    );
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", no_pipes, fail, forking), ir); };

    { crate::text::w(format_args!("{}:\n", fail), ir); };
    // The vector was built before the fork, so a fork that failed hands it back
    // here as well as on the parent's own path.
    { crate::text::w(format_args!("  call void @free(ptr {})\n", argv), ir); };
    store_raw(item, dest, Ty::Int(IntTy::I64), "-1", ir);
    { crate::text::w(format_args!("  br label %{}\n", end), ir); };

    { crate::text::w(format_args!("{}:\n", forking), ir); };
    let pid = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @fork()\n", pid), ir); };
    let no_child = temps.next();
    { crate::text::w(format_args!("  %{} = icmp slt i32 %{}, 0\n", no_child, pid), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", no_child, fail, forked), ir); };

    { crate::text::w(format_args!("{}:\n", forked), ir); };
    let is_child = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", is_child, pid), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", is_child, child, parent), ir); };

    // The child: the two write ends become its stdout and stderr, the four
    // descriptors it was handed are closed, its own environment variables are set
    // and the program is executed. Nothing after `execvp` runs but a failure.
    { crate::text::w(format_args!("{}:\n", child), ir); };
    let out_write = load_pipe_end(ir, temps, &out_pipe, 1);
    let err_write = load_pipe_end(ir, temps, &err_pipe, 1);
    { crate::text::w(format_args!("  call i32 @dup2(i32 {}, i32 1)\n", out_write), ir); };
    { crate::text::w(format_args!("  call i32 @dup2(i32 {}, i32 2)\n", err_write), ir); };
    // stdin is `/dev/null`, which is what `output()` is: a child that reads would
    // otherwise take the parent's own input, and rustc's `output` gives it nothing
    // to read.
    let devnull = temps.slot("[10 x i8]");
    let devnull_at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds [10 x i8], ptr %{}, i64 0, i64 0\n", devnull_at, devnull), ir); };
    { crate::text::w(format_args!("  store i64 7815273878500238383, ptr %{}\n", devnull_at), ir); };
    let devnull_tail = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 8\n", devnull_tail, devnull_at), ir); };
    { crate::text::w(format_args!("  store i16 108, ptr %{}\n", devnull_tail), ir); };
    let null_fd = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @open(ptr %{}, i32 0, i32 0)\n", null_fd, devnull_at), ir); };
    { crate::text::w(format_args!("  call i32 @dup2(i32 %{}, i32 0)\n", null_fd), ir); };
    { crate::text::w(format_args!("  call i32 @close(i32 %{})\n", null_fd), ir); };
    for (slot, end) in [(&out_pipe, 0), (&out_pipe, 1), (&err_pipe, 0), (&err_pipe, 1)] {
        let descriptor = load_pipe_end(ir, temps, slot, end);
        { crate::text::w(format_args!("  call i32 @close(i32 {})\n", descriptor), ir); };
    }
    write_child_env(ir, temps, &format!("%{spec}"), &env_count);
    let first = temps.next();
    { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", first, argv), ir); };
    { crate::text::w(format_args!("  call i32 @execvp(ptr %{}, ptr {})\n", first, argv), ir); };
    { crate::text::w(format_args!("  call void @_exit(i32 127)\n"), ir); };
    { crate::text::w(format_args!("  unreachable\n"), ir); };

    // The parent: the read ends are drained through `poll` until both report
    // end-of-file, then the child is reaped and its answer written down.
    { crate::text::w(format_args!("{}:\n", parent), ir); };
    let out_read = load_pipe_end(ir, temps, &out_pipe, 0);
    let err_read = load_pipe_end(ir, temps, &err_pipe, 0);
    let out_write_end = load_pipe_end(ir, temps, &out_pipe, 1);
    let err_write_end = load_pipe_end(ir, temps, &err_pipe, 1);
    { crate::text::w(format_args!("  call i32 @close(i32 {})\n", out_write_end), ir); };
    { crate::text::w(format_args!("  call i32 @close(i32 {})\n", err_write_end), ir); };
    let out_buffer = PipeBuffer::start(ir, temps);
    let err_buffer = PipeBuffer::start(ir, temps);
    let watching = temps.slot("[2 x { i32, i16, i16 }]");
    let out_watch = temps.next();
    crate::text::w(format_args!("  %{out_watch} = getelementptr inbounds [2 x {{ i32, i16, i16 }}], ptr %{watching}, i64 0, i64 0\n"), ir);
    store_pollfd(ir, temps, &format!("%{out_watch}"), &out_read);
    let err_watch = temps.next();
    crate::text::w(format_args!("  %{err_watch} = getelementptr inbounds [2 x {{ i32, i16, i16 }}], ptr %{watching}, i64 0, i64 1\n"), ir);
    store_pollfd(ir, temps, &format!("%{err_watch}"), &err_read);

    let (poll_head, out_ready, out_read_bb, out_done_bb, err_ready, err_read_bb, err_done_bb, swept, drained) = (
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
    );
    { crate::text::w(format_args!("  br label %{}\n", poll_head), ir); };
    { crate::text::w(format_args!("{}:\n", poll_head), ir); };
    let ready = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @poll(ptr %{}, i64 2, i32 2000)\n", ready, watching), ir); };
    { crate::text::w(format_args!("  br label %{}\n", out_ready), ir); };
    let streams = [
        (out_watch.clone(), out_ready.clone(), out_read_bb, out_done_bb, err_ready.clone()),
        (err_watch.clone(), err_ready, err_read_bb, err_done_bb, swept.clone()),
    ];
    for (watch, ready_bb, read_bb, done_bb, next_bb) in streams {
        { crate::text::w(format_args!("{}:\n", ready_bb), ir); };
        let revents_at = temps.next();
        crate::text::w(format_args!("  %{revents_at} = getelementptr inbounds {{ i32, i16, i16 }}, ptr %{watch}, i32 0, i32 2\n"), ir);
        let revents = temps.next();
        { crate::text::w(format_args!("  %{} = load i16, ptr %{}\n", revents, revents_at), ir); };
        let armed = temps.next();
        { crate::text::w(format_args!("  %{} = icmp ne i16 %{}, 0\n", armed, revents), ir); };
        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", armed, read_bb, done_bb), ir); };
        { crate::text::w(format_args!("{}:\n", read_bb), ir); };
        let buffer = match watch == out_watch { true => &out_buffer, false => &err_buffer };
        drain_pipe(ir, temps, buffer, &format!("%{watch}"));
        { crate::text::w(format_args!("  br label %{}\n", done_bb), ir); };
        { crate::text::w(format_args!("{}:\n", done_bb), ir); };
        { crate::text::w(format_args!("  br label %{}\n", next_bb), ir); };
    }
    { crate::text::w(format_args!("{}:\n", swept), ir); };
    // A stream is finished when its watch record says so: the drain writes `-1`
    // there at the end of the stream, and `poll` reports nothing for that slot.
    let out_end = watched_descriptor(ir, temps, &format!("%{out_watch}"));
    let err_end = watched_descriptor(ir, temps, &format!("%{err_watch}"));
    let out_closed = temps.next();
    { crate::text::w(format_args!("  %{} = icmp slt i32 {}, 0\n", out_closed, out_end), ir); };
    let err_closed = temps.next();
    { crate::text::w(format_args!("  %{} = icmp slt i32 {}, 0\n", err_closed, err_end), ir); };
    let both_end = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", both_end, out_closed, err_closed), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", both_end, drained, poll_head), ir); };

    { crate::text::w(format_args!("{}:\n", drained), ir); };
    { crate::text::w(format_args!("  call i32 @close(i32 {})\n", out_read), ir); };
    { crate::text::w(format_args!("  call i32 @close(i32 {})\n", err_read), ir); };
    let status = temps.slot("i32");
    { crate::text::w(format_args!("  call i32 @waitpid(i32 %{}, ptr %{}, i32 0)\n", pid, status), ir); };
    // The vector `execvp` was handed belongs to this process; the child's copy
    // went with the image it replaced. It is nobody's once the child is reaped.
    { crate::text::w(format_args!("  call void @free(ptr {})\n", argv), ir); };
    let reported = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", reported, status), ir); };
    let exit_at = field_pointer(item, output_ty, 0, output, temps, ir)?;
    let raw_at = temps.next();
    crate::text::w(format_args!("  %{raw_at} = getelementptr inbounds {{ i32 }}, ptr {exit_at}, i32 0, i32 0\n"), ir);
    { crate::text::w(format_args!("  store i32 %{}, ptr %{}\n", reported, raw_at), ir); };
    let out_field = field_pointer(item, output_ty, 1, output, temps, ir)?;
    let stdout = out_buffer.value(ir, temps);
    crate::text::w(format_args!("  store {{ ptr, i64, i64 }} {stdout}, ptr {out_field}\n"), ir);
    let err_field = field_pointer(item, output_ty, 2, output, temps, ir)?;
    let stderr = err_buffer.value(ir, temps);
    crate::text::w(format_args!("  store {{ ptr, i64, i64 }} {stderr}, ptr {err_field}\n"), ir);
    store_raw(item, dest, Ty::Int(IntTy::I64), "0", ir);
    { crate::text::w(format_args!("  br label %{}\n", end), ir); };
    { crate::text::w(format_args!("{}:\n", end), ir); };
    Ok(())
}

/// The descriptor a watch record is polling: `-1` once its stream ended.
fn watched_descriptor(ir: &mut String, temps: &mut TempCounter, watch: &str) -> String {
    let at = temps.next();
    crate::text::w(format_args!("  %{at} = getelementptr inbounds {{ i32, i16, i16 }}, ptr {watch}, i32 0, i32 0\n"), ir);
    let descriptor = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", descriptor, at), ir); };
    format!("%{descriptor}")
}

/// One `pollfd` as `poll` takes it: the descriptor, `POLLIN` in its events, and
/// no state of its own.
fn store_pollfd(ir: &mut String, temps: &mut TempCounter, at: &str, descriptor: &str) {
    let first = temps.next();
    crate::text::w(format_args!("  %{first} = insertvalue {{ i32, i16, i16 }} zeroinitializer, i32 {descriptor}, 0\n"), ir);
    let second = temps.next();
    crate::text::w(format_args!("  %{second} = insertvalue {{ i32, i16, i16 }} %{first}, i16 1, 1\n"), ir);
    crate::text::w(format_args!("  store {{ i32, i16, i16 }} %{second}, ptr {at}\n"), ir);
}

/// One end of a pipe, by its index in the `[2 x i32]` a `pipe` call filled.
fn load_pipe_end(ir: &mut String, temps: &mut TempCounter, pipe: &str, end: i32) -> String {
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds [2 x i32], ptr %{}, i64 0, i64 {}\n", at, pipe, end), ir); };
    let descriptor = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", descriptor, at), ir); };
    format!("%{descriptor}")
}

/// What one pipe's bytes are held in: a `Vec`'s three words in slots of their
/// own, grown by doubling before a read that would not fit.
struct PipeBuffer {
    pointer: String,
    len: String,
    cap: String,
}

impl PipeBuffer {
    fn start(ir: &mut String, temps: &mut TempCounter) -> PipeBuffer {
        let pointer = temps.slot("ptr");
        let len = temps.slot("i64");
        let cap = temps.slot("i64");
        let room = temps.next();
        { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 {})\n", room, PIPE_CHUNK), ir); };
        { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", room, pointer), ir); };
        { crate::text::w(format_args!("  store i64 0, ptr %{}\n", len), ir); };
        { crate::text::w(format_args!("  store i64 {}, ptr %{}\n", PIPE_CHUNK, cap), ir); };
        PipeBuffer { pointer, len, cap }
    }

    /// The three words as one `{ ptr, i64, i64 }` value.
    fn value(&self, ir: &mut String, temps: &mut TempCounter) -> String {
        let held = temps.next();
        { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", held, self.pointer), ir); };
        let length = temps.next();
        { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", length, self.len), ir); };
        let room = temps.next();
        { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", room, self.cap), ir); };
        let first = temps.next();
        crate::text::w(format_args!("  %{first} = insertvalue {{ ptr, i64, i64 }} zeroinitializer, ptr %{held}, 0\n"), ir);
        let second = temps.next();
        crate::text::w(format_args!("  %{second} = insertvalue {{ ptr, i64, i64 }} %{first}, i64 %{length}, 1\n"), ir);
        let third = temps.next();
        crate::text::w(format_args!("  %{third} = insertvalue {{ ptr, i64, i64 }} %{second}, i64 %{room}, 2\n"), ir);
        format!("%{third}")
    }
}

/// One read from a pipe into its buffer, growing first when there is no room.
/// A read of nothing is the end of the stream: the descriptor in the watch record
/// is set to `-1`, which `poll` never reports and which the loop reads as done.
fn drain_pipe(ir: &mut String, temps: &mut TempCounter, buffer: &PipeBuffer, watch: &String) {
    let length = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", length, buffer.len), ir); };
    let room = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", room, buffer.cap), ir); };
    let left = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", left, room, length), ir); };
    let tight = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, {}\n", tight, left, PIPE_CHUNK), ir); };
    let (grow, read, join) = (temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", tight, grow, read), ir); };
    { crate::text::w(format_args!("{}:\n", grow), ir); };
    let held = temps.next();
    { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", held, buffer.pointer), ir); };
    let doubled = temps.next();
    { crate::text::w(format_args!("  %{} = mul i64 %{}, 2\n", doubled, room), ir); };
    let grown = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @realloc(ptr %{}, i64 %{})\n", grown, held, doubled), ir); };
    { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", grown, buffer.pointer), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", doubled, buffer.cap), ir); };
    { crate::text::w(format_args!("  br label %{}\n", read), ir); };
    { crate::text::w(format_args!("{}:\n", read), ir); };
    let held = temps.next();
    { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", held, buffer.pointer), ir); };
    let length = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", length, buffer.len), ir); };
    let room = temps.next();
    { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", room, buffer.cap), ir); };
    let destination = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 %{}\n", destination, held, length), ir); };
    let free = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", free, room, length), ir); };
    let descriptor_at = temps.next();
    crate::text::w(format_args!("  %{descriptor_at} = getelementptr inbounds {{ i32, i16, i16 }}, ptr {watch}, i32 0, i32 0\n"), ir);
    let descriptor = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", descriptor, descriptor_at), ir); };
    let got = temps.next();
    { crate::text::w(format_args!("  %{} = call i64 @read(i32 %{}, ptr %{}, i64 %{})\n", got, descriptor, destination, free), ir); };
    let ended = temps.next();
    { crate::text::w(format_args!("  %{} = icmp slt i64 %{}, 1\n", ended, got), ir); };
    let (finish, take, done) = (temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", ended, finish, take), ir); };
    { crate::text::w(format_args!("{}:\n", take), ir); };
    let advanced = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, %{}\n", advanced, length, got), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", advanced, buffer.len), ir); };
    { crate::text::w(format_args!("  br label %{}\n", done), ir); };
    { crate::text::w(format_args!("{}:\n", finish), ir); };
    { crate::text::w(format_args!("  store i32 -1, ptr %{}\n", descriptor_at), ir); };
    { crate::text::w(format_args!("  br label %{}\n", done), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", join), ir); };
}

/// An `ExitStatus`'s two readings: whether the child exited at all, and the code
/// it exited with. A status is the signal in the low seven bits and the code above
/// them, and a signal that ended the child is no exit code at all.
fn exit_status_words(
    item: &CodegenItem<'_>,
    args: &[Operand],
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, String), String> {
    let status = pointer_arg(item, args, 0, temps, ir)?;
    let ty = operand_ty(item, &args[0]).ok_or("an exit status with no type")?;
    let raw_at = field_pointer(item, ty, 0, &status, temps, ir)?;
    let raw_word = temps.next();
    crate::text::w(format_args!("  %{raw_word} = getelementptr inbounds {{ i32 }}, ptr {raw_at}, i32 0, i32 0\n"), ir);
    let raw = temps.next();
    { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", raw, raw_word), ir); };
    let signal = temps.next();
    { crate::text::w(format_args!("  %{} = and i32 %{}, 127\n", signal, raw), ir); };
    let exited = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", exited, signal), ir); };
    let shifted = temps.next();
    { crate::text::w(format_args!("  %{} = lshr i32 %{}, 8\n", shifted, raw), ir); };
    let code = temps.next();
    { crate::text::w(format_args!("  %{} = and i32 %{}, 255\n", code, shifted), ir); };
    Ok((format!("%{exited}"), format!("%{code}")))
}
