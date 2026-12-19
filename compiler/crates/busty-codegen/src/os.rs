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
            ir.push_str(&format!("  store [144 x i8] zeroinitializer, ptr %{scratch}\n"));
            let status = temps.next();
            ir.push_str(&format!("  %{status} = call i32 @stat(ptr {path}, ptr %{scratch})\n"));
            let ok = temps.next();
            ir.push_str(&format!("  %{ok} = icmp eq i32 %{status}, 0\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{ok}, i64 0, i64 -1\n"));
            // st_mode at 24 and st_size at 48 in glibc's `struct stat` on x86_64:
            // the two fields `Metadata` carries, copied out of the scratch buffer.
            let mode_at = temps.next();
            ir.push_str(&format!("  %{mode_at} = getelementptr [144 x i8], ptr %{scratch}, i64 0, i64 24\n"));
            let mode = temps.next();
            ir.push_str(&format!("  %{mode} = load i32, ptr %{mode_at}\n"));
            let size_at = temps.next();
            ir.push_str(&format!("  %{size_at} = getelementptr [144 x i8], ptr %{scratch}, i64 0, i64 48\n"));
            let size = temps.next();
            ir.push_str(&format!("  %{size} = load i64, ptr %{size_at}\n"));
            // The `Metadata` the call was handed is the one `stat`'s two fields are
            // copied into; its type is the reference the caller passed.
            let metadata = operand_ty(item, &args[1]).ok_or("a metadata destination with no type")?;
            let (len_slot, mode_slot) =
                (field_pointer(item, metadata, 0, &out, temps, ir)?, field_pointer(item, metadata, 1, &out, temps, ir)?);
            ir.push_str(&format!("  store i64 %{size}, ptr {len_slot}\n"));
            ir.push_str(&format!("  store i32 %{mode}, ptr {mode_slot}\n"));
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
            ir.push_str(&format!("  %{base} = getelementptr inbounds [{} x i8], ptr %{buffer}, i64 0, i64 0\n", PATH_BUF));
            ir.push_str(&format!("  call void @llvm.memcpy.p0.p0.i64(ptr %{base}, ptr {source}, i64 {clamped}, i1 false)\n"));
            let end = temps.next();
            ir.push_str(&format!("  %{end} = getelementptr i8, ptr %{base}, i64 {clamped}\n"));
            ir.push_str(&format!("  store i8 0, ptr %{end}\n"));
            let len = clamped;
            // Every separator is a directory to make on the way: the path is
            // walked in place, each `/` written as a NUL and put back after its
            // prefix has been made.
            let counter = temps.slot("i64");
            ir.push_str(&format!("  store i64 1, ptr %{counter}\n"));
            let head = temps.next();
            let slot = temps.next();
            let more = temps.next();
            let body = temps.next();
            let step = temps.next();
            let done = temps.next();
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{head}:\n"));
            ir.push_str(&format!("  %{slot} = load i64, ptr %{counter}\n"));
            ir.push_str(&format!("  %{more} = icmp ult i64 %{slot}, {len}\n"));
            ir.push_str(&format!("  br i1 %{more}, label %{body}, label %{done}\n"));
            ir.push_str(&format!("{body}:\n"));
            let at = temps.next();
            ir.push_str(&format!("  %{at} = getelementptr i8, ptr %{base}, i64 %{slot}\n"));
            let byte = temps.next();
            ir.push_str(&format!("  %{byte} = load i8, ptr %{at}\n"));
            let separator = temps.next();
            ir.push_str(&format!("  %{separator} = icmp eq i8 %{byte}, 47\n"));
            let split = temps.next();
            let keep = temps.next();
            ir.push_str(&format!("  br i1 %{separator}, label %{split}, label %{keep}\n"));
            ir.push_str(&format!("{split}:\n"));
            ir.push_str(&format!("  store i8 0, ptr %{at}\n"));
            ir.push_str(&format!("  call i32 @mkdir(ptr %{base}, i32 {DIR_MODE})\n"));
            ir.push_str(&format!("  store i8 47, ptr %{at}\n"));
            ir.push_str(&format!("  br label %{step}\n"));
            ir.push_str(&format!("{keep}:\n"));
            ir.push_str(&format!("  br label %{step}\n"));
            ir.push_str(&format!("{step}:\n"));
            let next = temps.next();
            ir.push_str(&format!("  %{next} = add i64 %{slot}, 1\n"));
            ir.push_str(&format!("  store i64 %{next}, ptr %{counter}\n"));
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{done}:\n"));
            let status = temps.next();
            ir.push_str(&format!("  %{status} = call i32 @mkdir(ptr %{base}, i32 {DIR_MODE})\n"));
            // An existing directory is what `create_dir_all` promises, not a
            // failure: `EEXIST` reads as success.
            let made = temps.next();
            ir.push_str(&format!("  %{made} = icmp eq i32 %{status}, 0\n"));
            let bufs = temps.next();
            ir.push_str(&format!("  %{bufs} = call ptr @__errno_location()\n"));
            let code = temps.next();
            ir.push_str(&format!("  %{code} = load i32, ptr %{bufs}\n"));
            let exists = temps.next();
            ir.push_str(&format!("  %{exists} = icmp eq i32 %{code}, 17\n"));
            let fine = temps.next();
            ir.push_str(&format!("  %{fine} = or i1 %{made}, %{exists}\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{fine}, i64 0, i64 -1\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsRemoveFile => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let status = temps.next();
            ir.push_str(&format!("  %{status} = call i32 @unlink(ptr {path})\n"));
            let ok = temps.next();
            ir.push_str(&format!("  %{ok} = icmp eq i32 %{status}, 0\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{ok}, i64 0, i64 -1\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsWrite => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let (data, len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let fd = temps.next();
            ir.push_str(&format!(
                "  %{fd} = call i32 @open(ptr {path}, i32 {O_CREAT_TRUNC}, i32 {CREATE_MODE})\n"
            ));
            let failed = temps.next();
            ir.push_str(&format!("  %{failed} = icmp slt i32 %{fd}, 0\n"));
            let wrote = temps.slot("i64");
            ir.push_str(&format!("  store i64 0, ptr %{wrote}\n"));
            // Whether the open itself failed, kept because an empty `contents` makes
            // "everything was written" true of a file that was never opened.
            let opened = temps.slot("i1");
            let holding = temps.next();
            ir.push_str(&format!("  %{holding} = xor i1 %{failed}, true\n"));
            ir.push_str(&format!("  store i1 %{holding}, ptr %{opened}\n"));
            let head = temps.next();
            let body = temps.next();
            let done = temps.next();
            let short = temps.next();
            ir.push_str(&format!("  br i1 %{failed}, label %{short}, label %{head}\n"));
            ir.push_str(&format!("{head}:\n"));
            let offset = temps.next();
            ir.push_str(&format!("  %{offset} = load i64, ptr %{wrote}\n"));
            let left = temps.next();
            ir.push_str(&format!("  %{left} = icmp ult i64 %{offset}, {len}\n"));
            ir.push_str(&format!("  br i1 %{left}, label %{body}, label %{done}\n"));
            ir.push_str(&format!("{body}:\n"));
            let here = temps.next();
            ir.push_str(&format!("  %{here} = getelementptr i8, ptr {data}, i64 %{offset}\n"));
            let rest = temps.next();
            ir.push_str(&format!("  %{rest} = sub i64 {len}, %{offset}\n"));
            let count = temps.next();
            ir.push_str(&format!("  %{count} = call i64 @write(i32 %{fd}, ptr %{here}, i64 %{rest})\n"));
            let stalled = temps.next();
            ir.push_str(&format!("  %{stalled} = icmp slt i64 %{count}, 1\n"));
            let advanced = temps.next();
            ir.push_str(&format!("  %{advanced} = add i64 %{offset}, %{count}\n"));
            ir.push_str(&format!("  store i64 %{advanced}, ptr %{wrote}\n"));
            ir.push_str(&format!("  br i1 %{stalled}, label %{short}, label %{head}\n"));
            ir.push_str(&format!("{done}:\n"));
            ir.push_str(&format!("  call i32 @close(i32 %{fd})\n"));
            ir.push_str(&format!("  br label %{short}\n"));
            let end = temps.next();
            ir.push_str(&format!("{short}:\n"));
            ir.push_str(&format!("  %{end} = load i64, ptr %{wrote}\n"));
            let complete = temps.next();
            ir.push_str(&format!("  %{complete} = icmp eq i64 %{end}, {len}\n"));
            let was_opened = temps.next();
            ir.push_str(&format!("  %{was_opened} = load i1, ptr %{opened}\n"));
            let whole = temps.next();
            ir.push_str(&format!("  %{whole} = and i1 %{complete}, %{was_opened}\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{whole}, i64 0, i64 -1\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsReadDir => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let handle = temps.next();
            ir.push_str(&format!("  %{handle} = call ptr @opendir(ptr {path})\n"));
            let missing = temps.next();
            ir.push_str(&format!("  %{missing} = icmp eq ptr %{handle}, null\n"));
            let as_int = temps.next();
            ir.push_str(&format!("  %{as_int} = ptrtoint ptr %{handle} to i64\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{missing}, i64 -1, i64 %{as_int}\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::ReadDirClose => {
            let (handle, _) = value_of(item, &args[0].clone(), temps, ir)?;
            let dir = temps.next();
            ir.push_str(&format!("  %{dir} = inttoptr i64 {handle} to ptr\n"));
            ir.push_str(&format!("  call i32 @closedir(ptr %{dir})\n"));
            Ok(())
        }
        Intrinsic::FileOpen | Intrinsic::FileCreate => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let flags = match intrinsic {
                Intrinsic::FileCreate => O_CREAT_TRUNC,
                _ => O_RDONLY,
            };
            let fd = temps.next();
            ir.push_str(&format!(
                "  %{fd} = call i32 @open(ptr {path}, i32 {flags}, i32 {CREATE_MODE})\n"
            ));
            let wide = temps.next();
            ir.push_str(&format!("  %{wide} = sext i32 %{fd} to i64\n"));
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
            ir.push_str(&format!("  %{count} = call i64 @{call}(i32 {fd}, ptr {data}, i64 {len})\n"));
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
            ir.push_str(&format!("  %{narrow} = trunc i64 {fd} to i32\n"));
            ir.push_str(&format!("  call i32 @close(i32 %{narrow})\n"));
            Ok(())
        }
        Intrinsic::FileSeek => {
            let fd = file_descriptor(item, args, temps, ir)?;
            let (offset, _) = value_of(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let (whence, _) = value_of(item, &args.get(2).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let moved = temps.next();
            ir.push_str(&format!("  %{moved} = call i64 @lseek(i32 {fd}, i64 {offset}, i32 {whence})\n"));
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
                    ir.push_str(&format!("  %{result} = load i64, ptr {address}\n"));
                }
                _ => {
                    let mode = temps.next();
                    ir.push_str(&format!("  %{mode} = load i32, ptr {address}\n"));
                    let kind = temps.next();
                    ir.push_str(&format!("  %{kind} = and i32 %{mode}, 61440\n"));
                    let want = match intrinsic {
                        Intrinsic::MetadataIsFile => 32768,
                        _ => 16384,
                    };
                    ir.push_str(&format!("  %{result} = icmp eq i32 %{kind}, {want}\n"));
                }
            }
            // The destination's own width: a `u64` for the length and the `i1` a
            // `bool` is, which is what `store_raw` writes through.
            let written = match intrinsic {
                Intrinsic::MetadataLen => format!("i64 %{result}"),
                _ => format!("i1 %{result}"),
            };
            ir.push_str(&format!("  store {written}, ptr %l{}\n", dest.0));
            Ok(())
        }
        // `is_x86_feature_detected!("avx2")`: one `cpuid` of the machine the
        // program runs on, answered as the `bool` the macro is. The runtime takes
        // the feature's id and answers 1 or 0, and the comparison is here rather
        // than in C because a `bool` in this build is an `i1` at the store.
        Intrinsic::CpuFeature => {
            let (feature, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let answer = temps.next();
            ir.push_str(&format!("  %{answer} = call i32 @busty_cpu_feature(i32 {feature})\n"));
            let truth = temps.next();
            ir.push_str(&format!("  %{truth} = icmp ne i32 %{answer}, 0\n"));
            ir.push_str(&format!("  store i1 %{truth}, ptr %l{}\n", dest.0));
            Ok(())
        }
        // `EscapeDebug`'s per-scalar question: `busty_escape_kind(code)` answers
        // `0`, `1` or `2` — printed, escaped, or escaped only as a first scalar —
        // and the surface reads it as the `u32` it declares.
        Intrinsic::EscapeKind => {
            let (code, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let answer = temps.next();
            ir.push_str(&format!("  %{answer} = call i32 @busty_escape_kind(i32 {code})\n"));
            ir.push_str(&format!("  store i32 %{answer}, ptr %l{}\n", dest.0));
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
            ir.push_str(&format!("  %{with_data} = insertvalue {{ ptr, i64 }} undef, ptr {data}, 0\n"));
            let pair = temps.next();
            ir.push_str(&format!("  %{pair} = insertvalue {{ ptr, i64 }} %{with_data}, i64 {len}, 1\n"));
            ir.push_str(&format!("  store {{ ptr, i64 }} %{pair}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::DirEntryFileName => {
            let entry = pointer_arg(item, args, 0, temps, ir)?;
            let ty = operand_ty(item, &args[0]).ok_or("an entry with no type")?;
            let start = field_pointer(item, ty, 0, &entry, temps, ir)?;
            let length = temps.next();
            ir.push_str(&format!("  %{length} = call i64 @strlen(ptr {start})\n"));
            let with_ptr = temps.next();
            ir.push_str(&format!(
                "  %{with_ptr} = insertvalue {{ ptr, i64 }} undef, ptr {start}, 0\n"
            ));
            let text = temps.next();
            ir.push_str(&format!(
                "  %{text} = insertvalue {{ ptr, i64 }} %{with_ptr}, i64 %{length}, 1\n"
            ));
            ir.push_str(&format!("  store {{ ptr, i64 }} %{text}, ptr %l{}\n", dest.0));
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
            ir.push_str(&format!("  %{raw} = call ptr @getenv(ptr {name})\n"));
            let missing = temps.next();
            ir.push_str(&format!("  %{missing} = icmp eq ptr %{raw}, null\n"));
            let start = temps.next();
            ir.push_str(&format!("  %{start} = select i1 %{missing}, ptr {name}, ptr %{raw}\n"));
            let measured = temps.next();
            ir.push_str(&format!("  %{measured} = call i64 @strlen(ptr %{start})\n"));
            let length = temps.next();
            ir.push_str(&format!("  %{length} = select i1 %{missing}, i64 0, i64 %{measured}\n"));
            let with_ptr = temps.next();
            ir.push_str(&format!("  %{with_ptr} = insertvalue {{ ptr, i64 }} undef, ptr %{start}, 0\n"));
            let value = temps.next();
            ir.push_str(&format!("  %{value} = insertvalue {{ ptr, i64 }} %{with_ptr}, i64 %{length}, 1\n"));
            ir.push_str(&format!("  store {{ ptr, i64 }} %{value}, ptr %l{}\n", dest.0));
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
            ir.push_str(&format!("  %{argc32} = load i32, ptr @busty_argc\n"));
            let argc = temps.next();
            ir.push_str(&format!("  %{argc} = sext i32 %{argc32} to i64\n"));
            let argv = temps.next();
            ir.push_str(&format!("  %{argv} = load ptr, ptr @busty_argv\n"));
            let bytes = temps.next();
            ir.push_str(&format!("  %{bytes} = mul i64 %{argc}, 24\n"));
            let buf = temps.next();
            ir.push_str(&format!("  %{buf} = call ptr @malloc(i64 %{bytes})\n"));
            let idx = temps.next();
            ir.push_str(&format!("  %{idx} = alloca i64\n"));
            ir.push_str(&format!("  store i64 0, ptr %{idx}\n"));
            let (head, body, exit) = (temps.label(), temps.label(), temps.label());
            // A block starts at a terminator's branch, never by falling into a
            // label: without this the module reads under the native encoder and is
            // `expected instruction opcode` to LLVM.
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{head}:\n"));
            let i = temps.next();
            ir.push_str(&format!("  %{i} = load i64, ptr %{idx}\n"));
            let more = temps.next();
            ir.push_str(&format!("  %{more} = icmp ult i64 %{i}, %{argc}\n"));
            ir.push_str(&format!("  br i1 %{more}, label %{body}, label %{exit}\n"));
            ir.push_str(&format!("{body}:\n"));
            let slot = temps.next();
            ir.push_str(&format!("  %{slot} = getelementptr ptr, ptr %{argv}, i64 %{i}\n"));
            let arg = temps.next();
            ir.push_str(&format!("  %{arg} = load ptr, ptr %{slot}\n"));
            let len = temps.next();
            ir.push_str(&format!("  %{len} = call i64 @strlen(ptr %{arg})\n"));
            // Each word is copied into a block of its own. The table `main`
            // received belongs to the C runtime, not to the allocator, and an
            // `OsString` here is a `String`: its release is a `free` of the first
            // word, so a word that pointed at `argv` would be an invalid free the
            // moment a vector of them was dropped.
            let len_bytes = temps.next();
            ir.push_str(&format!("  %{len_bytes} = add i64 %{len}, 1\n"));
            let word = temps.next();
            ir.push_str(&format!("  %{word} = call ptr @malloc(i64 %{len_bytes})\n"));
            ir.push_str(&format!("  call void @llvm.memcpy.p0.p0.i64(ptr %{word}, ptr %{arg}, i64 %{len_bytes}, i1 false)\n"));
            let off = temps.next();
            ir.push_str(&format!("  %{off} = mul i64 %{i}, 24\n"));
            let elem = temps.next();
            ir.push_str(&format!("  %{elem} = getelementptr i8, ptr %{buf}, i64 %{off}\n"));
            ir.push_str(&format!("  store ptr %{word}, ptr %{elem}\n"));
            let len_at = temps.next();
            ir.push_str(&format!("  %{len_at} = getelementptr i8, ptr %{elem}, i64 8\n"));
            ir.push_str(&format!("  store i64 %{len}, ptr %{len_at}\n"));
            let cap_at = temps.next();
            ir.push_str(&format!("  %{cap_at} = getelementptr i8, ptr %{elem}, i64 16\n"));
            ir.push_str(&format!("  store i64 %{len_bytes}, ptr %{cap_at}\n"));
            let next = temps.next();
            ir.push_str(&format!("  %{next} = add i64 %{i}, 1\n"));
            ir.push_str(&format!("  store i64 %{next}, ptr %{idx}\n"));
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{exit}:\n"));
            ir.push_str(&format!("  store ptr %{buf}, ptr %l{}\n", dest.0));
            let len_slot = temps.next();
            ir.push_str(&format!("  %{len_slot} = getelementptr i8, ptr %l{}, i64 8\n", dest.0));
            ir.push_str(&format!("  store i64 %{argc}, ptr %{len_slot}\n"));
            let cap_slot = temps.next();
            ir.push_str(&format!("  %{cap_slot} = getelementptr i8, ptr %l{}, i64 16\n", dest.0));
            ir.push_str(&format!("  store i64 %{argc}, ptr %{cap_slot}\n"));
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
            ir.push_str(&format!("  %{base} = getelementptr inbounds [{} x i8], ptr %{buffer}, i64 0, i64 0\n", PATH_BUF));
            ir.push_str(&format!("  store i8 0, ptr %{base}\n"));
            let status = temps.next();
            ir.push_str(&format!("  %{status} = call ptr @getcwd(ptr %{base}, i64 {PATH_BUF})\n"));
            let ok = temps.next();
            ir.push_str(&format!("  %{ok} = icmp ne ptr %{status}, null\n"));
            let measured = temps.next();
            ir.push_str(&format!("  %{measured} = call i64 @strlen(ptr %{base})\n"));
            let len = temps.next();
            ir.push_str(&format!("  %{len} = select i1 %{ok}, i64 %{measured}, i64 0\n"));
            let bytes = temps.next();
            ir.push_str(&format!("  %{bytes} = add i64 %{len}, 1\n"));
            let want = temps.next();
            ir.push_str(&format!("  %{want} = select i1 %{ok}, i64 %{bytes}, i64 0\n"));
            let data = temps.next();
            ir.push_str(&format!("  %{data} = call ptr @malloc(i64 %{want})\n"));
            ir.push_str(&format!("  call void @llvm.memcpy.p0.p0.i64(ptr %{data}, ptr %{base}, i64 %{want}, i1 false)\n"));
            ir.push_str(&format!("  store ptr %{data}, ptr {out}\n"));
            let len_at = temps.next();
            ir.push_str(&format!("  %{len_at} = getelementptr i8, ptr {out}, i64 8\n"));
            ir.push_str(&format!("  store i64 %{len}, ptr %{len_at}\n"));
            let cap_at = temps.next();
            ir.push_str(&format!("  %{cap_at} = getelementptr i8, ptr {out}, i64 16\n"));
            ir.push_str(&format!("  store i64 %{want}, ptr %{cap_at}\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{ok}, i64 0, i64 -1\n"));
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
            ir.push_str(&format!("  %{shim} = extractvalue {{ ptr, ptr }} {value}, 0\n"));
            let mut environment = "null".to_owned();
            if !row.captures.is_empty() {
                let source = temps.next();
                ir.push_str(&format!("  %{source} = extractvalue {{ ptr, ptr }} {value}, 1\n"));
                let bytes = crate::size_of(item, Ty::Adt(row.env));
                let copy = temps.next();
                ir.push_str(&format!("  %{copy} = call ptr @malloc(i64 {bytes})\n"));
                ir.push_str(&format!(
                    "  call void @llvm.memcpy.p0.p0.i64(ptr %{copy}, ptr %{source}, i64 {bytes}, i1 false)\n"
                ));
                environment = format!("%{copy}");
            }
            // The answer's block is one byte wide at least, so a value with no
            // bytes still has an address the trampoline can store through and the
            // joining thread can give back.
            let slot_bytes = crate::size_of(item, answer).max(1);
            let slot = temps.next();
            ir.push_str(&format!("  %{slot} = call ptr @malloc(i64 {slot_bytes})\n"));
            let job = temps.next();
            ir.push_str(&format!("  %{job} = call ptr @malloc(i64 24)\n"));
            ir.push_str(&format!("  store ptr %{slot}, ptr %{job}\n"));
            let shim_at = temps.next();
            ir.push_str(&format!("  %{shim_at} = getelementptr i8, ptr %{job}, i64 8\n"));
            ir.push_str(&format!("  store ptr %{shim}, ptr %{shim_at}\n"));
            let env_at = temps.next();
            ir.push_str(&format!("  %{env_at} = getelementptr i8, ptr %{job}, i64 16\n"));
            ir.push_str(&format!("  store ptr {environment}, ptr %{env_at}\n"));
            let handle = temps.slot("i64");
            ir.push_str(&format!("  store i64 0, ptr %{handle}\n"));
            let created = temps.next();
            ir.push_str(&format!(
                "  %{created} = call i32 @pthread_create(ptr %{handle}, ptr null, ptr @{}, ptr %{job})\n",
                crate::thread_symbol(item, id)
            ));
            let failed = temps.next();
            ir.push_str(&format!("  %{failed} = icmp ne i32 %{created}, 0\n"));
            let (gone, alive) = (temps.label(), temps.label());
            ir.push_str(&format!("  br i1 %{failed}, label %{gone}, label %{alive}\n"));
            ir.push_str(&format!("{gone}:\n  call void @exit(i32 101)\n  unreachable\n"));
            ir.push_str(&format!("{alive}:\n"));
            let tid = temps.next();
            ir.push_str(&format!("  %{tid} = load i64, ptr %{handle}\n"));
            let handle_ty = item.llvm(dest_ty);
            let named = temps.next();
            ir.push_str(&format!("  %{named} = insertvalue {handle_ty} undef, i64 %{tid}, 0\n"));
            let with_job = temps.next();
            ir.push_str(&format!("  %{with_job} = insertvalue {handle_ty} %{named}, ptr %{job}, 1\n"));
            let with_slot = temps.next();
            ir.push_str(&format!("  %{with_slot} = insertvalue {handle_ty} %{with_job}, ptr %{slot}, 2\n"));
            ir.push_str(&format!("  store {handle_ty} %{with_slot}, ptr %l{}\n", dest.0));
            Ok(())
        }
        // `JoinHandle::join`: wait for the thread, read the value it stored, and
        // give both blocks back. The read happens before the frees, and the value is
        // the caller's, so nothing it holds points into either block.
        Intrinsic::ThreadJoin => {
            let handle = pointer_arg(item, args, 0, temps, ir)?;
            let tid = temps.next();
            ir.push_str(&format!("  %{tid} = load i64, ptr {handle}\n"));
            let job_at = temps.next();
            ir.push_str(&format!("  %{job_at} = getelementptr i8, ptr {handle}, i64 8\n"));
            let job = temps.next();
            ir.push_str(&format!("  %{job} = load ptr, ptr %{job_at}\n"));
            let slot_at = temps.next();
            ir.push_str(&format!("  %{slot_at} = getelementptr i8, ptr {handle}, i64 16\n"));
            let slot = temps.next();
            ir.push_str(&format!("  %{slot} = load ptr, ptr %{slot_at}\n"));
            let env_at = temps.next();
            ir.push_str(&format!("  %{env_at} = getelementptr i8, ptr %{job}, i64 16\n"));
            let environment = temps.next();
            ir.push_str(&format!("  %{environment} = load ptr, ptr %{env_at}\n"));
            ir.push_str(&format!("  call i32 @pthread_join(i64 %{tid}, ptr null)\n"));
            if item.llvm(dest_ty) == "void" {
                store_raw(item, dest, dest_ty, "0", ir);
            } else {
                let answered = temps.next();
                ir.push_str(&format!("  %{answered} = load {}, ptr %{slot}\n", item.llvm(dest_ty)));
                store_raw(item, dest, dest_ty, &format!("%{answered}"), ir);
            }
            ir.push_str(&format!("  call void @free(ptr %{slot})\n"));
            // The environment's copy is a block of its own, and a closure that
            // captured nothing has none: `free(null)` is what the null it stored
            // then gets, which is no allocation at all.
            ir.push_str(&format!("  call void @free(ptr %{environment})\n"));
            ir.push_str(&format!("  call void @free(ptr %{job})\n"));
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
            ir.push_str(&format!("  %{seconds} = extractvalue {shape} {value}, 0\n"));
            let nanos32 = temps.next();
            ir.push_str(&format!("  %{nanos32} = extractvalue {shape} {value}, 1\n"));
            let nanos = temps.next();
            ir.push_str(&format!("  %{nanos} = zext i32 %{nanos32} to i64\n"));
            let request = temps.slot("[2 x i64]");
            let secs_at = temps.next();
            ir.push_str(&format!(
                "  %{secs_at} = getelementptr inbounds [2 x i64], ptr %{request}, i64 0, i64 0\n"
            ));
            ir.push_str(&format!("  store i64 %{seconds}, ptr %{secs_at}\n"));
            let nanos_at = temps.next();
            ir.push_str(&format!(
                "  %{nanos_at} = getelementptr inbounds [2 x i64], ptr %{request}, i64 0, i64 1\n"
            ));
            ir.push_str(&format!("  store i64 %{nanos}, ptr %{nanos_at}\n"));
            ir.push_str(&format!("  call i32 @nanosleep(ptr %{request}, ptr null)\n"));
            store_raw(item, dest, dest_ty, "0", ir);
            Ok(())
        }
        // `available_parallelism`: `_SC_NPROCESSORS_ONLN`'s own number, and -1
        // where `sysconf` could not answer, which the `Result` reads as the error.
        Intrinsic::AvailableParallelism => {
            let count = temps.next();
            ir.push_str(&format!("  %{count} = call i64 @sysconf(i32 {SC_NPROCESSORS_ONLN})\n"));
            store_raw(item, dest, dest_ty, &format!("%{count}"), ir);
            Ok(())
        }
        Intrinsic::ReadDirNext => {
            let handle = pointer_arg(item, args, 0, temps, ir)?;
            let entry = pointer_arg(item, args, 1, temps, ir)?;
            let naked = temps.next();
            ir.push_str(&format!("  %{naked} = load i64, ptr {handle}\n"));
            let dir = temps.next();
            ir.push_str(&format!("  %{dir} = inttoptr i64 %{naked} to ptr\n"));
            // `readdir` reports the end of a directory and an error the same way,
            // so `errno` is cleared first: a null with a zero `errno` is the end.
            let buffers = temps.next();
            ir.push_str(&format!("  %{buffers} = call ptr @__errno_location()\n"));
            ir.push_str(&format!("  store i32 0, ptr %{buffers}\n"));
            // `.` and `..` are not entries a directory has, by `read_dir`'s own
            // contract: rustc skips them, so this does too, before the name is
            // handed to the caller.
            let again = temps.next();
            ir.push_str(&format!("  br label %{again}\n"));
            ir.push_str(&format!("{again}:\n"));
            let found = temps.next();
            ir.push_str(&format!("  %{found} = call ptr @readdir(ptr %{dir})\n"));
            let empty = temps.next();
            ir.push_str(&format!("  %{empty} = icmp eq ptr %{found}, null\n"));
            let filled_bb = temps.next();
            let end_bb = temps.next();
            let join = temps.next();
            let dot_bb = temps.next();
            ir.push_str(&format!("  br i1 %{empty}, label %{end_bb}, label %{dot_bb}\n"));
            ir.push_str(&format!("{dot_bb}:\n"));
            let name_at = temps.next();
            ir.push_str(&format!("  %{name_at} = getelementptr i8, ptr %{found}, i64 19\n"));
            let first_byte = temps.next();
            ir.push_str(&format!("  %{first_byte} = load i8, ptr %{name_at}\n"));
            let is_dot = temps.next();
            ir.push_str(&format!("  %{is_dot} = icmp eq i8 %{first_byte}, 46\n"));
            let stop_bb = temps.next();
            ir.push_str(&format!("  br i1 %{is_dot}, label %{stop_bb}, label %{filled_bb}\n"));
            ir.push_str(&format!("{stop_bb}:\n"));
            let second_at = temps.next();
            ir.push_str(&format!("  %{second_at} = getelementptr i8, ptr %{name_at}, i64 1\n"));
            let second_byte = temps.next();
            ir.push_str(&format!("  %{second_byte} = load i8, ptr %{second_at}\n"));
            let is_dot_dot = temps.next();
            ir.push_str(&format!("  %{is_dot_dot} = icmp eq i8 %{second_byte}, 46\n"));
            let third_at = temps.next();
            let third_byte = temps.next();
            let ends = temps.next();
            let longer = temps.next();
            ir.push_str(&format!("  br i1 %{is_dot_dot}, label %{third_at}, label %{ends}\n"));
            ir.push_str(&format!("{third_at}:\n"));
            ir.push_str(&format!("  %{third_byte} = getelementptr i8, ptr %{name_at}, i64 2\n"));
            ir.push_str(&format!("  %{longer} = load i8, ptr %{third_byte}\n"));
            let tail = temps.next();
            ir.push_str(&format!("  %{tail} = icmp eq i8 %{longer}, 0\n"));
            ir.push_str(&format!("  br i1 %{tail}, label %{again}, label %{filled_bb}\n"));
            ir.push_str(&format!("{ends}:\n"));
            let lone = temps.next();
            ir.push_str(&format!("  %{lone} = icmp eq i8 %{second_byte}, 0\n"));
            ir.push_str(&format!("  br i1 %{lone}, label %{again}, label %{filled_bb}\n"));
            ir.push_str(&format!("{filled_bb}:\n"));
            // One entry: the name is `d_name` at offset 19 of `struct dirent`, and
            // it is copied into the entry's own buffer because `readdir` reuses its
            // own on the next call.
            let name = temps.next();
            ir.push_str(&format!("  %{name} = getelementptr i8, ptr %{found}, i64 19\n"));
            let ty = operand_ty(item, &args[1]).ok_or("an entry with no type")?;
            let start = field_pointer(item, ty, 0, &entry, temps, ir)?;
            let length = temps.next();
            ir.push_str(&format!("  %{length} = call i64 @strlen(ptr %{name})\n"));
            let copied = temps.next();
            ir.push_str(&format!("  %{copied} = add i64 %{length}, 1\n"));
            ir.push_str(&format!(
                "  call void @llvm.memcpy.p0.p0.i64(ptr {start}, ptr %{name}, i64 %{copied}, i1 false)\n"
            ));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{end_bb}:\n"));
            let code = temps.next();
            ir.push_str(&format!("  %{code} = load i32, ptr %{buffers}\n"));
            let failed = temps.next();
            ir.push_str(&format!("  %{failed} = icmp ne i32 %{code}, 0\n"));
            let ended = temps.next();
            ir.push_str(&format!("  %{ended} = select i1 %{failed}, i32 -1, i32 0\n"));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{join}:\n"));
            let status = temps.next();
            ir.push_str(&format!("  %{status} = phi i32 [ 1, %{filled_bb} ], [ %{ended}, %{end_bb} ]\n"));
            ir.push_str(&format!("  store i32 %{status}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::OsErrorKind => {
            let buffers = temps.next();
            ir.push_str(&format!("  %{buffers} = call ptr @__errno_location()\n"));
            let code = temps.next();
            ir.push_str(&format!("  %{code} = load i32, ptr %{buffers}\n"));
            let kind = kind_of_errno(&code, temps, ir, "  ");
            let narrowed = temps.next();
            ir.push_str(&format!("  %{narrowed} = trunc i32 {kind} to i8\n"));
            ir.push_str(&format!("  store i8 %{narrowed}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::Utf8ValidUpTo => {
            let problem = pointer_arg(item, args, 0, temps, ir)?;
            let ty = operand_ty(item, &args[0]).ok_or("a UTF-8 error with no type")?;
            let slot = field_pointer(item, ty, 0, &problem, temps, ir)?;
            // The error keeps the validator's one word — `((valid_up_to + 1) << 3)
            // | error_len` — so the offset is the answer shifted back down.
            let packed = temps.next();
            ir.push_str(&format!("  %{packed} = load i64, ptr {slot}\n"));
            let scaled = temps.next();
            ir.push_str(&format!("  %{scaled} = ashr i64 %{packed}, 3\n"));
            let valid = temps.next();
            ir.push_str(&format!("  %{valid} = sub i64 %{scaled}, 1\n"));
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
            ir.push_str(&format!("  %{code} = load i8, ptr {slot}\n"));
            let tag = temps.next();
            ir.push_str(&format!("  %{tag} = zext i8 %{code} to i32\n"));
            let enum_ty = item.llvm(dest_ty);
            let made = temps.next();
            ir.push_str(&format!("  %{made} = insertvalue {enum_ty} undef, i32 %{tag}, 0\n"));
            ir.push_str(&format!("  store {enum_ty} %{made}, ptr %l{}\n", dest.0));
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
            ir.push_str(&format!("  %{width} = call i64 @busty_utf8_encode(i32 {code}, ptr {data})\n"));
            let small = temps.next();
            ir.push_str(&format!("  %{small} = icmp ult i64 {len}, %{width}\n"));
            let (pain, room) = (temps.label(), temps.label());
            ir.push_str(&format!("  br i1 %{small}, label %{pain}, label %{room}\n"));
            ir.push_str(&format!(
                "{pain}:\n  call void @busty_panic_encode()\n  unreachable\n{room}:\n"
            ));
            let pair = temps.next();
            ir.push_str(&format!("  %{pair} = insertvalue {{ ptr, i64 }} undef, ptr {data}, 0\n"));
            let view = temps.next();
            ir.push_str(&format!("  %{view} = insertvalue {{ ptr, i64 }} %{pair}, i64 %{width}, 1\n"));
            ir.push_str(&format!("  store {{ ptr, i64 }} %{view}, ptr %l{}\n", dest.0));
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
            ir.push_str(&format!("  %{raw} = call ptr @getenv(ptr {name})\n"));
            let missing = temps.next();
            ir.push_str(&format!("  %{missing} = icmp eq ptr %{raw}, null\n"));
            let start = temps.next();
            ir.push_str(&format!("  %{start} = select i1 %{missing}, ptr {name}, ptr %{raw}\n"));
            let measured = temps.next();
            ir.push_str(&format!("  %{measured} = call i64 @strlen(ptr %{start})\n"));
            let length = temps.next();
            ir.push_str(&format!("  %{length} = select i1 %{missing}, i64 0, i64 %{measured}\n"));
            let option = item.llvm(dest_ty);
            ir.push_str(&format!("  store {option} zeroinitializer, ptr %l{}\n", dest.0));
            let (set_bb, join) = (temps.label(), temps.label());
            ir.push_str(&format!("  br i1 %{missing}, label %{join}, label %{set_bb}\n"));
            ir.push_str(&format!("{set_bb}:\n"));
            // The copy is made here and not before the branch: a variable that is
            // not set answers `None`, and a buffer allocated for it would be the
            // one byte per miss that a program polling an optional variable leaks
            // forever.
            let owned = copy_cstr(ir, temps, &format!("%{start}"), &format!("%{length}"));
            // The tag, then the payload at the offset its alignment puts it at: one
            // byte for the tag, then the eight-byte boundary a `String`'s first
            // word needs. `size_of` and LLVM's own layout agree on that offset.
            ir.push_str(&format!("  store i1 1, ptr %l{}\n", dest.0));
            let payload = temps.next();
            ir.push_str(&format!("  %{payload} = getelementptr i8, ptr %l{}, i64 8\n", dest.0));
            ir.push_str(&format!("  store ptr {owned}, ptr %{payload}\n"));
            let len_at = temps.next();
            ir.push_str(&format!("  %{len_at} = getelementptr i8, ptr %{payload}, i64 8\n"));
            ir.push_str(&format!("  store i64 %{length}, ptr %{len_at}\n"));
            let cap_at = temps.next();
            ir.push_str(&format!("  %{cap_at} = getelementptr i8, ptr %{payload}, i64 16\n"));
            ir.push_str(&format!("  store i64 %{length}, ptr %{cap_at}\n"));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{join}:\n"));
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
            ir.push_str(&format!("  %{at} = load i64, ptr {at_at}\n"));
            let sep_at = field_pointer(item, reference, 2, &base, temps, ir)?;
            let sep = temps.next();
            ir.push_str(&format!("  %{sep} = load i32, ptr {sep_at}\n"));
            let (separator, separator_len) = utf8_separator(&sep, temps, ir);
            // The walk's own cursor, in a slot rather than a phi: the loop has
            // three entries into its head and one of them is a jump back.
            let cursor = temps.slot("i64");
            ir.push_str(&format!("  store i64 %{at}, ptr %{cursor}\n"));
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
            ir.push_str(&format!("  %{exhausted} = icmp ugt i64 %{at}, {text_len}\n"));
            ir.push_str(&format!("  br i1 %{exhausted}, label %{none}, label %{head}\n"));
            ir.push_str(&format!("{none}:\n"));
            ir.push_str(&format!("  store {opt} zeroinitializer, ptr %l{}\n", dest.0));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{head}:\n"));
            let here = temps.next();
            ir.push_str(&format!("  %{here} = load i64, ptr %{cursor}\n"));
            let past = temps.next();
            ir.push_str(&format!("  %{past} = icmp uge i64 %{here}, {text_len}\n"));
            ir.push_str(&format!("  br i1 %{past}, label %{tail}, label %{probe}\n"));
            // A separator is a `char`'s own bytes — one to four of them — so the
            // probe first asks whether the whole sequence fits and then compares
            // it. A `&str` here is always well-formed text, so a lead byte never
            // appears inside another scalar and a sequence match can only start on
            // a boundary.
            ir.push_str(&format!("{probe}:\n"));
            let ends = temps.next();
            ir.push_str(&format!("  %{ends} = add i64 %{here}, {separator_len}\n"));
            let fits = temps.next();
            ir.push_str(&format!("  %{fits} = icmp ule i64 %{ends}, {text_len}\n"));
            ir.push_str(&format!("  br i1 %{fits}, label %{first}, label %{step}\n"));
            ir.push_str(&format!("{first}:\n"));
            let first_at = temps.next();
            ir.push_str(&format!("  %{first_at} = getelementptr i8, ptr {text}, i64 %{here}\n"));
            let first_byte = temps.next();
            ir.push_str(&format!("  %{first_byte} = load i8, ptr %{first_at}\n"));
            let first_want = temps.next();
            ir.push_str(&format!("  %{first_want} = load i8, ptr {separator}\n"));
            let first_hit = temps.next();
            ir.push_str(&format!("  %{first_hit} = icmp eq i8 %{first_byte}, %{first_want}\n"));
            ir.push_str(&format!("  br i1 %{first_hit}, label %{more}, label %{step}\n"));
            ir.push_str(&format!("{more}:\n"));
            ir.push_str(&format!("  store i64 1, ptr %{matched}\n"));
            ir.push_str(&format!("  br label %{reached}\n"));
            // Every byte of the sequence, from the second on, compared at its own
            // offset — a one-byte separator skips the loop entirely.
            ir.push_str(&format!("{reached}:\n"));
            let index = temps.next();
            ir.push_str(&format!("  %{index} = load i64, ptr %{matched}\n"));
            let done = temps.next();
            ir.push_str(&format!("  %{done} = icmp uge i64 %{index}, {separator_len}\n"));
            ir.push_str(&format!("  br i1 %{done}, label %{found}, label %{compare}\n"));
            ir.push_str(&format!("{compare}:\n"));
            let text_here = temps.next();
            ir.push_str(&format!("  %{text_here} = add i64 %{here}, %{index}\n"));
            let text_at_here = temps.next();
            ir.push_str(&format!("  %{text_at_here} = getelementptr i8, ptr {text}, i64 %{text_here}\n"));
            let have = temps.next();
            ir.push_str(&format!("  %{have} = load i8, ptr %{text_at_here}\n"));
            let want_at = temps.next();
            ir.push_str(&format!("  %{want_at} = getelementptr i8, ptr {separator}, i64 %{index}\n"));
            let want = temps.next();
            ir.push_str(&format!("  %{want} = load i8, ptr %{want_at}\n"));
            let same = temps.next();
            ir.push_str(&format!("  %{same} = icmp eq i8 %{have}, %{want}\n"));
            let further = temps.next();
            ir.push_str(&format!("  %{further} = add i64 %{index}, 1\n"));
            ir.push_str(&format!("  br i1 %{same}, label %{matched_step}, label %{step}\n"));
            ir.push_str(&format!("{matched_step}:\n"));
            ir.push_str(&format!("  store i64 %{further}, ptr %{matched}\n"));
            ir.push_str(&format!("  br label %{reached}\n"));
            ir.push_str(&format!("{found}:\n"));
            let size = temps.next();
            ir.push_str(&format!("  %{size} = sub i64 %{here}, %{at}\n"));
            let after = temps.next();
            ir.push_str(&format!("  %{after} = add i64 %{here}, {separator_len}\n"));
            ir.push_str(&format!("  store i64 %{after}, ptr {at_at}\n"));
            let start = temps.next();
            ir.push_str(&format!("  %{start} = getelementptr i8, ptr {text}, i64 %{at}\n"));
            let built = option_of_str(ir, temps, &opt, &format!("%{start}"), &format!("%{size}"));
            ir.push_str(&format!("  store {opt} {built}, ptr %l{}\n", dest.0));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{step}:\n"));
            let forward = temps.next();
            ir.push_str(&format!("  %{forward} = add i64 %{here}, 1\n"));
            ir.push_str(&format!("  store i64 %{forward}, ptr %{cursor}\n"));
            ir.push_str(&format!("  br label %{head}\n"));
            // No separator left: the rest of the string is the last segment, and
            // the cursor is left one past the end. An input that ends in its
            // separator therefore answers one more, empty, segment — rustc's
            // answer too.
            ir.push_str(&format!("{tail}:\n"));
            let size = temps.next();
            ir.push_str(&format!("  %{size} = sub i64 {text_len}, %{at}\n"));
            let after = temps.next();
            ir.push_str(&format!("  %{after} = add i64 {text_len}, 1\n"));
            ir.push_str(&format!("  store i64 %{after}, ptr {at_at}\n"));
            let start = temps.next();
            ir.push_str(&format!("  %{start} = getelementptr i8, ptr {text}, i64 %{at}\n"));
            let built = option_of_str(ir, temps, &opt, &format!("%{start}"), &format!("%{size}"));
            ir.push_str(&format!("  store {opt} {built}, ptr %l{}\n", dest.0));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{join}:\n"));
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
            ir.push_str(&format!("  %{at} = load i64, ptr {at_at}\n"));
            let cursor = temps.slot("i64");
            ir.push_str(&format!("  store i64 %{at}, ptr %{cursor}\n"));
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
            ir.push_str(&format!("  %{exhausted} = icmp uge i64 %{at}, {text_len}\n"));
            ir.push_str(&format!("  br i1 %{exhausted}, label %{none}, label %{head}\n"));
            ir.push_str(&format!("{none}:\n"));
            ir.push_str(&format!("  store {opt} zeroinitializer, ptr %l{}\n", dest.0));
            ir.push_str(&format!("  br label %{join}\n"));
            // The walk: one byte at a time until the text ends or the byte is a
            // newline. `here` is the cursor in its slot, so the loop has one entry
            // and one back edge.
            ir.push_str(&format!("{head}:\n"));
            let here = temps.next();
            ir.push_str(&format!("  %{here} = load i64, ptr %{cursor}\n"));
            let past = temps.next();
            ir.push_str(&format!("  %{past} = icmp uge i64 %{here}, {text_len}\n"));
            ir.push_str(&format!("  br i1 %{past}, label %{tail}, label %{found}\n"));
            ir.push_str(&format!("{found}:\n"));
            let byte_at = temps.next();
            ir.push_str(&format!("  %{byte_at} = getelementptr i8, ptr {text}, i64 %{here}\n"));
            let byte = temps.next();
            ir.push_str(&format!("  %{byte} = load i8, ptr %{byte_at}\n"));
            let newline = temps.next();
            ir.push_str(&format!("  %{newline} = icmp eq i8 %{byte}, 10\n"));
            let step = temps.next();
            ir.push_str(&format!("  %{step} = add i64 %{here}, 1\n"));
            ir.push_str(&format!("  store i64 %{step}, ptr %{cursor}\n"));
            ir.push_str(&format!("  br i1 %{newline}, label %{more}, label %{head}\n"));
            // A separator found: the segment is `at..here`, its cursor moving to
            // one past the separator. An empty segment — two separators in a row —
            // has no byte to strip and is answered as it stands.
            ir.push_str(&format!("{more}:\n"));
            let next_at = temps.next();
            ir.push_str(&format!("  %{next_at} = add i64 %{here}, 1\n"));
            ir.push_str(&format!("  store i64 %{next_at}, ptr {at_at}\n"));
            let empty_segment = temps.next();
            ir.push_str(&format!("  %{empty_segment} = icmp eq i64 %{here}, %{at}\n"));
            ir.push_str(&format!("  br i1 %{empty_segment}, label %{empty}, label %{have_strip}\n"));
            ir.push_str(&format!("{have_strip}:\n"));
            let last_at = temps.next();
            ir.push_str(&format!("  %{last_at} = sub i64 %{here}, 1\n"));
            let last_ptr = temps.next();
            ir.push_str(&format!("  %{last_ptr} = getelementptr i8, ptr {text}, i64 %{last_at}\n"));
            let last = temps.next();
            ir.push_str(&format!("  %{last} = load i8, ptr %{last_ptr}\n"));
            let carriage = temps.next();
            ir.push_str(&format!("  %{carriage} = icmp eq i8 %{last}, 13\n"));
            ir.push_str(&format!("  br i1 %{carriage}, label %{strip}, label %{empty}\n"));
            ir.push_str(&format!("{strip}:\n"));
            let stripped = temps.next();
            ir.push_str(&format!("  %{stripped} = sub i64 %{here}, 1\n"));
            let start_ptr = temps.next();
            ir.push_str(&format!("  %{start_ptr} = getelementptr i8, ptr {text}, i64 %{at}\n"));
            let size = temps.next();
            ir.push_str(&format!("  %{size} = sub i64 %{stripped}, %{at}\n"));
            let built = option_of_str(ir, temps, &opt, &format!("%{start_ptr}"), &format!("%{size}"));
            ir.push_str(&format!("  store {opt} {built}, ptr %l{}\n", dest.0));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{empty}:\n"));
            let plain_ptr = temps.next();
            ir.push_str(&format!("  %{plain_ptr} = getelementptr i8, ptr {text}, i64 %{at}\n"));
            let plain_size = temps.next();
            ir.push_str(&format!("  %{plain_size} = sub i64 %{here}, %{at}\n"));
            let plain = option_of_str(ir, temps, &opt, &format!("%{plain_ptr}"), &format!("%{plain_size}"));
            ir.push_str(&format!("  store {opt} {plain}, ptr %l{}\n", dest.0));
            ir.push_str(&format!("  br label %{join}\n"));
            // No separator left: the rest of the text is the last line, and the
            // cursor is left past the end so the next call answers `None` rather
            // than the empty segment `Split` would answer here. Nothing is
            // stripped: rustc drops a `'\r'` only from a line a `'\n'` ended, so
            // `"x\r".lines()` is the one line `"x\r"` — a carriage return with no
            // line feed after it is the line's own last byte.
            ir.push_str(&format!("{tail}:\n"));
            let after = temps.next();
            ir.push_str(&format!("  %{after} = add i64 {text_len}, 1\n"));
            ir.push_str(&format!("  store i64 %{after}, ptr {at_at}\n"));
            ir.push_str(&format!("  br label %{empty}\n"));
            ir.push_str(&format!("{join}:\n"));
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
            ir.push_str(&format!("  %{at} = load i64, ptr {at_at}\n"));
            let pred_at = field_pointer(item, reference, 2, &base, temps, ir)?;
            let pred = temps.next();
            ir.push_str(&format!("  %{pred} = load ptr, ptr {pred_at}\n"));
            let cursor = temps.slot("i64");
            ir.push_str(&format!("  store i64 %{at}, ptr %{cursor}\n"));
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
            ir.push_str(&format!("  %{exhausted} = icmp ugt i64 %{at}, {text_len}\n"));
            ir.push_str(&format!("  br i1 %{exhausted}, label %{none}, label %{head}\n"));
            ir.push_str(&format!("{none}:\n"));
            ir.push_str(&format!("  store {opt} zeroinitializer, ptr %l{}\n", dest.0));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{head}:\n"));
            let here = temps.next();
            ir.push_str(&format!("  %{here} = load i64, ptr %{cursor}\n"));
            let past = temps.next();
            ir.push_str(&format!("  %{past} = icmp uge i64 %{here}, {text_len}\n"));
            ir.push_str(&format!("  br i1 %{past}, label %{tail}, label %{decode}\n"));
            ir.push_str(&format!("{decode}:\n"));
            emit_utf8_decode(temps, ir, &text, &format!("%{here}"), &scalar_slot, &len_slot, &call);
            ir.push_str(&format!("{call}:\n"));
            let scalar = temps.next();
            ir.push_str(&format!("  %{scalar} = load i32, ptr %{scalar_slot}\n"));
            let clen = temps.next();
            ir.push_str(&format!("  %{clen} = load i32, ptr %{len_slot}\n"));
            let hit = temps.next();
            ir.push_str(&format!("  %{hit} = call i1 %{pred}(i32 %{scalar})\n"));
            ir.push_str(&format!("  br i1 %{hit}, label %{found}, label %{step}\n"));
            ir.push_str(&format!("{step}:\n"));
            let clen64 = temps.next();
            ir.push_str(&format!("  %{clen64} = zext i32 %{clen} to i64\n"));
            let further = temps.next();
            ir.push_str(&format!("  %{further} = add i64 %{here}, %{clen64}\n"));
            ir.push_str(&format!("  store i64 %{further}, ptr %{cursor}\n"));
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{found}:\n"));
            let clen64 = temps.next();
            ir.push_str(&format!("  %{clen64} = zext i32 %{clen} to i64\n"));
            let size = temps.next();
            ir.push_str(&format!("  %{size} = sub i64 %{here}, %{at}\n"));
            let after = temps.next();
            ir.push_str(&format!("  %{after} = add i64 %{here}, %{clen64}\n"));
            ir.push_str(&format!("  store i64 %{after}, ptr {at_at}\n"));
            let start = temps.next();
            ir.push_str(&format!("  %{start} = getelementptr i8, ptr {text}, i64 %{at}\n"));
            let built = option_of_str(ir, temps, &opt, &format!("%{start}"), &format!("%{size}"));
            ir.push_str(&format!("  store {opt} {built}, ptr %l{}\n", dest.0));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{tail}:\n"));
            let size = temps.next();
            ir.push_str(&format!("  %{size} = sub i64 {text_len}, %{at}\n"));
            let after = temps.next();
            ir.push_str(&format!("  %{after} = add i64 {text_len}, 1\n"));
            ir.push_str(&format!("  store i64 %{after}, ptr {at_at}\n"));
            let start = temps.next();
            ir.push_str(&format!("  %{start} = getelementptr i8, ptr {text}, i64 %{at}\n"));
            let built = option_of_str(ir, temps, &opt, &format!("%{start}"), &format!("%{size}"));
            ir.push_str(&format!("  store {opt} {built}, ptr %l{}\n", dest.0));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{join}:\n"));
            Ok(())
        }
        Intrinsic::StrEq => {
            // Two strings are equal when they are the same length and no byte
            // differs, which is `memcmp`'s answer.
            let (left, left_len) = words(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let (right, right_len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let same_len = temps.next();
            ir.push_str(&format!("  %{same_len} = icmp eq i64 {left_len}, {right_len}\n"));
            let (differ, compare, join) = (temps.label(), temps.label(), temps.label());
            ir.push_str(&format!("  br i1 %{same_len}, label %{compare}, label %{differ}\n"));
            ir.push_str(&format!("{differ}:\n"));
            store_raw(item, dest, dest_ty, "0", ir);
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{compare}:\n"));
            let order = temps.next();
            ir.push_str(&format!("  %{order} = call i32 @memcmp(ptr {left}, ptr {right}, i64 {left_len})\n"));
            let equal = temps.next();
            ir.push_str(&format!("  %{equal} = icmp eq i32 %{order}, 0\n"));
            store_raw(item, dest, dest_ty, &format!("%{equal}"), ir);
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{join}:\n"));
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
            ir.push_str(&format!("  %{short} = call i64 @llvm.umin.i64(i64 {left_len}, i64 {right_len})\n"));
            let order = temps.next();
            ir.push_str(&format!("  %{order} = call i32 @memcmp(ptr {left}, ptr {right}, i64 %{short})\n"));
            // `-1`, `0`, `1`: the sign of `memcmp` where it decided, and the sign
            // of the length difference where every byte it read was equal.
            let above = temps.next();
            ir.push_str(&format!("  %{above} = icmp sgt i32 %{order}, 0\n"));
            let below = temps.next();
            ir.push_str(&format!("  %{below} = icmp slt i32 %{order}, 0\n"));
            let byte_order = temps.next();
            ir.push_str(&format!("  %{byte_order} = select i1 %{above}, i64 1, i64 -1\n"));
            let decided = temps.next();
            ir.push_str(&format!("  %{decided} = icmp ne i32 %{order}, 0\n"));
            let longer = temps.next();
            ir.push_str(&format!("  %{longer} = icmp sgt i64 {left_len}, {right_len}\n"));
            let shorter = temps.next();
            ir.push_str(&format!("  %{shorter} = icmp slt i64 {left_len}, {right_len}\n"));
            let len_above = temps.next();
            ir.push_str(&format!("  %{len_above} = select i1 %{longer}, i64 1, i64 0\n"));
            let len_below = temps.next();
            ir.push_str(&format!("  %{len_below} = select i1 %{shorter}, i64 -1, i64 %{len_above}\n"));
            let answer = temps.next();
            ir.push_str(&format!("  %{answer} = select i1 %{decided}, i64 %{byte_order}, i64 %{len_below}\n"));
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
            ir.push_str(&format!("  store i1 false, ptr %{negative}\n"));
            let cursor = temps.slot("i64");
            ir.push_str(&format!("  store i64 0, ptr %{cursor}\n"));
            let accumulator = temps.slot(w);
            ir.push_str(&format!("  store {w} 0, ptr %{accumulator}\n"));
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
            ir.push_str(&format!("  %{empty} = icmp eq i64 {text_len}, 0\n"));
            ir.push_str(&format!("  store i8 0, ptr {kind}\n"));
            ir.push_str(&format!("  br i1 %{empty}, label %{fail}, label %{sign}\n"));
            ir.push_str(&format!("{sign}:\n"));
            let first_at = temps.next();
            ir.push_str(&format!("  %{first_at} = getelementptr i8, ptr {text}, i64 0\n"));
            let first = temps.next();
            ir.push_str(&format!("  %{first} = load i8, ptr %{first_at}\n"));
            let is_minus = temps.next();
            ir.push_str(&format!("  %{is_minus} = icmp eq i8 %{first}, 45\n"));
            let is_plus = temps.next();
            ir.push_str(&format!("  %{is_plus} = icmp eq i8 %{first}, 43\n"));
            let signed_flag = temps.next();
            ir.push_str(&format!("  %{signed_flag} = icmp ne i64 {signed}, 0\n"));
            let (minus, plus, neither, dropped) = (temps.label(), temps.label(), temps.label(), temps.label());
            ir.push_str(&format!("  br i1 %{is_minus}, label %{minus}, label %{dropped}\n"));
            ir.push_str(&format!("{minus}:\n"));
            // A `u32` has no sign to carry: `-1` is not its number.
            ir.push_str(&format!("  store i1 %{signed_flag}, ptr %{negative}\n"));
            ir.push_str(&format!("  store i8 1, ptr {kind}\n"));
            ir.push_str(&format!("  br i1 %{signed_flag}, label %{plus}, label %{fail}\n"));
            ir.push_str(&format!("{dropped}:\n"));
            ir.push_str(&format!("  br i1 %{is_plus}, label %{plus}, label %{neither}\n"));
            ir.push_str(&format!("{plus}:\n"));
            // One character consumed, and there must be a digit after it.
            ir.push_str(&format!("  store i64 1, ptr %{cursor}\n"));
            let only_sign = temps.next();
            ir.push_str(&format!("  %{only_sign} = icmp eq i64 {text_len}, 1\n"));
            // A lone `-` is rustc's invalid digit, not its empty string.
            ir.push_str(&format!("  store i8 1, ptr {kind}\n"));
            ir.push_str(&format!("  br i1 %{only_sign}, label %{fail}, label %{head}\n"));
            ir.push_str(&format!("{neither}:\n"));
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{head}:\n"));
            let here = temps.next();
            ir.push_str(&format!("  %{here} = load i64, ptr %{cursor}\n"));
            let past = temps.next();
            ir.push_str(&format!("  %{past} = icmp uge i64 %{here}, {text_len}\n"));
            ir.push_str(&format!("  br i1 %{past}, label %{done}, label %{body}\n"));
            ir.push_str(&format!("{body}:\n"));
            let byte_at = temps.next();
            ir.push_str(&format!("  %{byte_at} = getelementptr i8, ptr {text}, i64 %{here}\n"));
            let byte = temps.next();
            ir.push_str(&format!("  %{byte} = load i8, ptr %{byte_at}\n"));
            let below = temps.next();
            ir.push_str(&format!("  %{below} = icmp ult i8 %{byte}, 48\n"));
            let above = temps.next();
            ir.push_str(&format!("  %{above} = icmp ugt i8 %{byte}, 57\n"));
            let notdigit = temps.next();
            ir.push_str(&format!("  %{notdigit} = or i1 %{below}, %{above}\n"));
            let (digit, grow) = (temps.label(), temps.label());
            ir.push_str(&format!("  store i8 1, ptr {kind}\n"));
            ir.push_str(&format!("  br i1 %{notdigit}, label %{fail}, label %{digit}\n"));
            ir.push_str(&format!("{digit}:\n"));
            let widened = temps.next();
            ir.push_str(&format!("  %{widened} = zext i8 %{byte} to {w}\n"));
            let value = temps.next();
            ir.push_str(&format!("  %{value} = sub {w} %{widened}, 48\n"));
            let held = temps.next();
            ir.push_str(&format!("  %{held} = load {w}, ptr %{accumulator}\n"));
            // Which pair of limits applies is the sign's answer, known now.
            let was_negative = temps.next();
            ir.push_str(&format!("  %{was_negative} = load i1, ptr %{negative}\n"));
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
            ir.push_str(&format!("  %{over} = icmp ugt {w} %{held}, %{limit_div}\n"));
            let level = temps.next();
            ir.push_str(&format!("  %{level} = icmp eq {w} %{held}, %{limit_div}\n"));
            let top = temps.next();
            ir.push_str(&format!("  %{top} = icmp ugt {w} %{value}, %{limit_digit}\n"));
            let tipping = temps.next();
            ir.push_str(&format!("  %{tipping} = and i1 %{level}, %{top}\n"));
            let too_big = temps.next();
            ir.push_str(&format!("  %{too_big} = or i1 %{over}, %{tipping}\n"));
            // A magnitude past the limit is "too large" or "too small" by the sign
            // the number was read with, which is a runtime answer only here.
            let overflow_kind = temps.next();
            ir.push_str(&format!("  %{overflow_kind} = select i1 %{was_negative}, i8 3, i8 2\n"));
            ir.push_str(&format!("  store i8 %{overflow_kind}, ptr {kind}\n"));
            ir.push_str(&format!("  br i1 %{too_big}, label %{fail}, label %{grow}\n"));
            ir.push_str(&format!("{grow}:\n"));
            let scaled = temps.next();
            ir.push_str(&format!("  %{scaled} = mul {w} %{held}, 10\n"));
            let summed = temps.next();
            ir.push_str(&format!("  %{summed} = add {w} %{scaled}, %{value}\n"));
            ir.push_str(&format!("  store {w} %{summed}, ptr %{accumulator}\n"));
            let advanced = temps.next();
            ir.push_str(&format!("  %{advanced} = add i64 %{here}, 1\n"));
            ir.push_str(&format!("  store i64 %{advanced}, ptr %{cursor}\n"));
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{done}:\n"));
            let held = temps.next();
            ir.push_str(&format!("  %{held} = load {w}, ptr %{accumulator}\n"));
            let was_negative = temps.next();
            ir.push_str(&format!("  %{was_negative} = load i1, ptr %{negative}\n"));
            let negated = temps.next();
            ir.push_str(&format!("  %{negated} = sub {w} 0, %{held}\n"));
            let answer = temps.next();
            ir.push_str(&format!("  %{answer} = select i1 %{was_negative}, {w} %{negated}, {w} %{held}\n"));
            store_raw(item, dest, dest_ty, &format!("%{answer}"), ir);
            ir.push_str(&format!("  store i1 true, ptr {flag}\n"));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{fail}:\n"));
            store_raw(item, dest, dest_ty, "0", ir);
            ir.push_str(&format!("  store i1 false, ptr {flag}\n"));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{join}:\n"));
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
            ir.push_str(&format!("  %{spec} = call ptr @malloc(i64 {SPEC_BYTES})\n"));
            store_word(ir, temps, &format!("%{spec}"), SPEC_PROGRAM, "ptr", &program);
            store_word(ir, temps, &format!("%{spec}"), SPEC_PROGRAM + 8, "i64", &program_len);
            store_word(ir, temps, &format!("%{spec}"), SPEC_ARGS_COUNT, "i64", "0");
            store_word(ir, temps, &format!("%{spec}"), SPEC_ENV_COUNT, "i64", "0");
            for stream in 0..3 {
                store_word(ir, temps, &format!("%{spec}"), SPEC_STDIO + 8 * stream, "i64", "0");
            }
            let made = temps.next();
            ir.push_str(&format!("  %{made} = insertvalue {command_ty} undef, ptr %{spec}, 0\n"));
            ir.push_str(&format!("  store {command_ty} %{made}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::CommandArg => {
            let command_ty = operand_ty(item, &args[0]).ok_or("a command with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let (value, len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            // The description is behind the first word of the `Command` the
            // caller borrowed; the argument lists live in the description.
            let spec = temps.next();
            ir.push_str(&format!("  %{spec} = load ptr, ptr {base}\n"));
            push_command_word(command_ty, &format!("%{spec}"), &value, &len, temps, ir)?;
            store_raw(item, dest, dest_ty, &base, ir);
            Ok(())
        }
        Intrinsic::CommandArgs => {
            let command_ty = operand_ty(item, &args[0]).ok_or("a command with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let spec = temps.next();
            ir.push_str(&format!("  %{spec} = load ptr, ptr {base}\n"));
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
            ir.push_str(&format!("  store i64 0, ptr %{index}\n"));
            let (head, body, join) = (temps.label(), temps.label(), temps.label());
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{head}:\n"));
            let at = temps.next();
            ir.push_str(&format!("  %{at} = load i64, ptr %{index}\n"));
            let past = temps.next();
            ir.push_str(&format!("  %{past} = icmp uge i64 %{at}, {count}\n"));
            ir.push_str(&format!("  br i1 %{past}, label %{join}, label %{body}\n"));
            ir.push_str(&format!("{body}:\n"));
            let slot = temps.next();
            ir.push_str(&format!("  %{slot} = getelementptr {slot_ty}, ptr {elements}, i64 %{at}\n"));
            let value = temps.next();
            ir.push_str(&format!("  %{value} = load ptr, ptr %{slot}\n"));
            let len_at = temps.next();
            ir.push_str(&format!("  %{len_at} = getelementptr {slot_ty}, ptr %{slot}, i32 0, i32 1\n"));
            let len = temps.next();
            ir.push_str(&format!("  %{len} = load i64, ptr %{len_at}\n"));
            push_command_word(command_ty, &described, &format!("%{value}"), &format!("%{len}"), temps, ir)?;
            let advanced = temps.next();
            ir.push_str(&format!("  %{advanced} = add i64 %{at}, 1\n"));
            ir.push_str(&format!("  store i64 %{advanced}, ptr %{index}\n"));
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{join}:\n"));
            store_raw(item, dest, dest_ty, &base, ir);
            Ok(())
        }
        Intrinsic::CommandEnv => {
            let command_ty = operand_ty(item, &args[0]).ok_or("a command with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let spec = temps.next();
            ir.push_str(&format!("  %{spec} = load ptr, ptr {base}\n"));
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
            ir.push_str(&format!("  call void @free(ptr {program})\n"));
            // An argument record is `{ ptr, i64 }` and an environment record is
            // `{ ptr, i64, ptr, i64 }` — the key and, for a removal, a null value.
            free_command_list(ir, temps, &spec, SPEC_ARGS_COUNT, 16, SPEC_ARGS, &[0]);
            free_command_list(ir, temps, &spec, SPEC_ENV_COUNT, 32, SPEC_ENV, &[0, 16]);
            ir.push_str(&format!("  call void @free(ptr {spec})\n"));
            Ok(())
        }
        // `Path::exists`, `is_dir` and `is_file`: one `stat`, then the answer
        // rustc's `Metadata` reads off it. A failed `stat` is `false` in all three,
        // which is rustc's answer for a path that is not there.
        Intrinsic::PathExists | Intrinsic::PathIsDir | Intrinsic::PathIsFile => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let scratch = temps.slot("[144 x i8]");
            ir.push_str(&format!("  store [144 x i8] zeroinitializer, ptr %{scratch}\n"));
            let status = temps.next();
            ir.push_str(&format!("  %{status} = call i32 @stat(ptr {path}, ptr %{scratch})\n"));
            let found = temps.next();
            ir.push_str(&format!("  %{found} = icmp eq i32 %{status}, 0\n"));
            let answer = match intrinsic {
                Intrinsic::PathExists => found,
                kind => {
                    // `st_mode` at 24, `S_IFMT` as the mask and `S_IFDIR`/`S_IFREG`
                    // as the bits, in glibc's `struct stat` on x86_64 — the same
                    // offsets `FsMetadata` reads its own two fields at.
                    let mode_at = temps.next();
                    ir.push_str(&format!("  %{mode_at} = getelementptr [144 x i8], ptr %{scratch}, i64 0, i64 24\n"));
                    let mode = temps.next();
                    ir.push_str(&format!("  %{mode} = load i32, ptr %{mode_at}\n"));
                    let masked = temps.next();
                    ir.push_str(&format!("  %{masked} = and i32 %{mode}, 61440\n"));
                    let wanted = temps.next();
                    let bits = match kind {
                        Intrinsic::PathIsDir => 16384,
                        _ => 32768,
                    };
                    ir.push_str(&format!("  %{wanted} = icmp eq i32 %{masked}, {bits}\n"));
                    let both = temps.next();
                    ir.push_str(&format!("  %{both} = and i1 %{found}, %{wanted}\n"));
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
            ir.push_str(&format!("  %{spec} = load ptr, ptr {base}\n"));
            let (value, stdio_ty) = value_of(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let declared = item.llvm(stdio_ty);
            let tag = temps.next();
            ir.push_str(&format!("  %{tag} = extractvalue {declared} {value}, 0\n"));
            let mode = temps.next();
            ir.push_str(&format!("  %{mode} = zext i32 %{tag} to i64\n"));
            let at = temps.next();
            ir.push_str(&format!("  %{at} = getelementptr i8, ptr %{spec}, i64 {}\n", SPEC_STDIO + 8 * stream));
            ir.push_str(&format!("  store i64 %{mode}, ptr %{at}\n"));
            store_raw(item, dest, dest_ty, &base, ir);
            Ok(())
        }
        // `Command::env_remove(key)`: the pair whose value pointer is null is the
        // child's own "remove this variable" marker.
        Intrinsic::CommandEnvRemove => {
            let command_ty = operand_ty(item, &args[0]).ok_or("a command with no type")?;
            let base = pointer_arg(item, args, 0, temps, ir)?;
            let spec = temps.next();
            ir.push_str(&format!("  %{spec} = load ptr, ptr {base}\n"));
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
            ir.push_str(&format!("  call void @exit(i32 {code})\n"));
            ir.push_str("  unreachable\n");
            Ok(())
        }
        // `alloc::alloc::alloc(size)`: one `malloc`, and a null answer the caller
        // reports through `handle_alloc_error`.
        Intrinsic::RawAlloc => {
            let (size, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let block = temps.next();
            ir.push_str(&format!("  %{block} = call ptr @malloc(i64 {size})\n"));
            store_raw(item, dest, dest_ty, &format!("%{block}"), ir);
            Ok(())
        }
        // `alloc::alloc::dealloc(ptr)`: one `free`.
        Intrinsic::RawDealloc => {
            let (pointer, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            ir.push_str(&format!("  call void @free(ptr {pointer})\n"));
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
            ir.push_str(&format!("  %{status} = call i32 @mkdir(ptr {path}, i32 {DIR_MODE})\n"));
            let ok = temps.next();
            ir.push_str(&format!("  %{ok} = icmp eq i32 %{status}, 0\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{ok}, i64 0, i64 -1\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        // `fs::remove_dir`: one `rmdir`, and the kernel refuses a directory that
        // still holds entries — which is what `remove_dir_all` empties first.
        Intrinsic::FsRemoveDir => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let status = temps.next();
            ir.push_str(&format!("  %{status} = call i32 @rmdir(ptr {path})\n"));
            let ok = temps.next();
            ir.push_str(&format!("  %{ok} = icmp eq i32 %{status}, 0\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{ok}, i64 0, i64 -1\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        // The number the failing call left in `errno`, beside the kind
        // `OsErrorKind` maps it to: `io::Error::raw_os_error` reads it.
        Intrinsic::Errno => {
            let buffers = temps.next();
            ir.push_str(&format!("  %{buffers} = call ptr @__errno_location()\n"));
            let code = temps.next();
            ir.push_str(&format!("  %{code} = load i32, ptr %{buffers}\n"));
            ir.push_str(&format!("  store i32 %{code}, ptr %l{}\n", dest.0));
            Ok(())
        }
        // The C library's text for an `errno`, which is the `message:` an
        // `io::Error`'s `Display` prints.
        Intrinsic::StrError => {
            let (raw, _) = value_of(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let text = temps.next();
            ir.push_str(&format!("  %{text} = call ptr @strerror(i32 {raw})\n"));
            let len = temps.next();
            ir.push_str(&format!("  %{len} = call i64 @strlen(ptr %{text})\n"));
            let data = temps.next();
            ir.push_str(&format!("  %{data} = insertvalue {{ ptr, i64 }} zeroinitializer, ptr %{text}, 0\n"));
            let full = temps.next();
            ir.push_str(&format!("  %{full} = insertvalue {{ ptr, i64 }} %{data}, i64 %{len}, 1\n"));
            store_raw(item, dest, dest_ty, &full, ir);
            Ok(())
        }
        Intrinsic::ExitStatusCode => {
            let opt = item.llvm(dest_ty);
            let (exited, code) = exit_status_words(item, args, temps, ir)?;
            // `{ i1, i32 }`: the code, or nothing at all when a signal ended the
            // child — which is rustc's answer for the same status.
            let tagged = temps.next();
            ir.push_str(&format!("  %{tagged} = insertvalue {opt} zeroinitializer, i1 {exited}, 0\n"));
            let full = temps.next();
            ir.push_str(&format!("  %{full} = insertvalue {opt} %{tagged}, i32 {code}, 1\n"));
            ir.push_str(&format!("  store {opt} %{full}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::ExitStatusSuccess => {
            let (exited, code) = exit_status_words(item, args, temps, ir)?;
            let clean = temps.next();
            ir.push_str(&format!("  %{clean} = icmp eq i32 {code}, 0\n"));
            let fine = temps.next();
            ir.push_str(&format!("  %{fine} = and i1 {exited}, %{clean}\n"));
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
        ir.push_str(&format!("{pad}%{hit} = icmp eq i32 %{code}, {errno}\n"));
        let selected = temps.next();
        ir.push_str(&format!("{pad}%{selected} = select i1 %{hit}, i32 {kind}, i32 {current}\n"));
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
    ir.push_str(&format!("  %{base} = getelementptr inbounds [{} x i8], ptr %{buffer}, i64 0, i64 0\n", PATH_BUF));
    // A path longer than the buffer is cut to fit rather than copied past its end:
    // the copy length is clamped, so the kernel is handed a shorter path and
    // answers `ENOENT`, which the caller reads as an error like any other.
    let copy = temps.next();
    ir.push_str(&format!("  %{copy} = call i64 @llvm.umin.i64(i64 {len}, i64 {})\n", PATH_BUF - 1));
    ir.push_str(&format!("  call void @llvm.memcpy.p0.p0.i64(ptr %{base}, ptr {data}, i64 %{copy}, i1 false)\n"));
    let end = temps.next();
    ir.push_str(&format!("  %{end} = getelementptr i8, ptr %{base}, i64 %{copy}\n"));
    ir.push_str(&format!("  store i8 0, ptr %{end}\n"));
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
            ir.push_str(&format!("  %{narrow} = trunc i64 {len} to i32\n"));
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
    ir.push_str(&format!("  %{b0p} = getelementptr i8, ptr {text}, i64 {here}\n"));
    let b0 = temps.next();
    ir.push_str(&format!("  %{b0} = load i8, ptr %{b0p}\n"));
    let b0z = temps.next();
    ir.push_str(&format!("  %{b0z} = zext i8 %{b0} to i32\n"));
    let is_one = temps.next();
    ir.push_str(&format!("  %{is_one} = icmp ult i32 %{b0z}, 128\n"));
    let (one, two, three, four, two_body, three_body) =
        (temps.label(), temps.label(), temps.label(), temps.label(), temps.label(), temps.label());
    ir.push_str(&format!("  br i1 %{is_one}, label %{one}, label %{two}\n"));
    ir.push_str(&format!("{two}:\n"));
    let is_two = temps.next();
    ir.push_str(&format!("  %{is_two} = icmp ult i32 %{b0z}, 224\n"));
    ir.push_str(&format!("  br i1 %{is_two}, label %{two_body}, label %{three}\n"));
    ir.push_str(&format!("{three}:\n"));
    let is_three = temps.next();
    ir.push_str(&format!("  %{is_three} = icmp ult i32 %{b0z}, 240\n"));
    ir.push_str(&format!("  br i1 %{is_three}, label %{three_body}, label %{four}\n"));
    macro_rules! assemble {
        ($width:expr, $shift:expr, $bits:expr) => {{
            let masked = temps.next();
            ir.push_str(&format!("  %{masked} = and i32 %{b0z}, {}\n", $bits));
            let mut acc = temps.next();
            ir.push_str(&format!("  %{acc} = shl i32 %{masked}, {}\n", $shift));
            for off in 1..$width {
                let at = temps.next();
                ir.push_str(&format!("  %{at} = add i64 {here}, {off}\n"));
                let ptr = temps.next();
                ir.push_str(&format!("  %{ptr} = getelementptr i8, ptr {text}, i64 %{at}\n"));
                let raw = temps.next();
                ir.push_str(&format!("  %{raw} = load i8, ptr %{ptr}\n"));
                let part = temps.next();
                ir.push_str(&format!("  %{part} = zext i8 %{raw} to i32\n"));
                let part_masked = temps.next();
                ir.push_str(&format!("  %{part_masked} = and i32 %{part}, 63\n"));
                let part_shifted = temps.next();
                let part_shift = ($width - 1 - off as i32) * 6;
                ir.push_str(&format!("  %{part_shifted} = shl i32 %{part_masked}, {part_shift}\n"));
                let joined = temps.next();
                ir.push_str(&format!("  %{joined} = or i32 %{acc}, %{part_shifted}\n"));
                acc = joined;
            }
            ir.push_str(&format!("  store i32 %{acc}, ptr %{scalar_slot}\n"));
            ir.push_str(&format!("  store i32 {}, ptr %{len_slot}\n", $width));
            ir.push_str(&format!("  br label %{call_label}\n"));
        }};
    }
    ir.push_str(&format!("{two_body}:\n"));
    assemble!(2, 6, 31);
    ir.push_str(&format!("{three_body}:\n"));
    assemble!(3, 12, 15);
    ir.push_str(&format!("{four}:\n"));
    assemble!(4, 18, 7);
    ir.push_str(&format!("{one}:\n"));
    ir.push_str(&format!("  store i32 %{b0z}, ptr %{scalar_slot}\n"));
    ir.push_str(&format!("  store i32 1, ptr %{len_slot}\n"));
    ir.push_str(&format!("  br label %{call_label}\n"));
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
            ir.push_str(&format!("  %{data} = load ptr, ptr %{pointer}\n"));
            let len_at = temps.next();
            ir.push_str(&format!(
                "  %{len_at} = getelementptr {{ ptr, i64 }}, ptr %l{}, i32 0, i32 1\n",
                local.0
            ));
            let len = temps.next();
            ir.push_str(&format!("  %{len} = load i64, ptr %{len_at}\n"));
            Ok((format!("%{data}"), format!("%{len}")))
        }
        other => {
            let (value, _) = value_of(item, other, temps, ir)?;
            let slot = temps.slot("{ ptr, i64 }");
            ir.push_str(&format!("  store {{ ptr, i64 }} {value}, ptr %{slot}\n"));
            let pointer = temps.next();
            ir.push_str(&format!("  %{pointer} = getelementptr {{ ptr, i64 }}, ptr %{slot}, i32 0, i32 0\n"));
            let data = temps.next();
            ir.push_str(&format!("  %{data} = load ptr, ptr %{pointer}\n"));
            let len_at = temps.next();
            ir.push_str(&format!("  %{len_at} = getelementptr {{ ptr, i64 }}, ptr %{slot}, i32 0, i32 1\n"));
            let len = temps.next();
            ir.push_str(&format!("  %{len} = load i64, ptr %{len_at}\n"));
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
    ir.push_str(&format!(
        "  %{address} = getelementptr inbounds {struct_ty}, ptr {pointer}, i32 0, i32 {slot}\n"
    ));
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
    ir.push_str(&format!("  %{fd} = load i32, ptr {address}\n"));
    Ok(format!("%{fd}"))
}

/// A `char` separator's own UTF-8 bytes, laid in a four-byte frame slot, and how
/// many of them there are: `split` breaks between whole chars, so the walk
/// compares the sequence the scalar encodes rather than one byte — `"aéb".split
/// ('é')` is two parts, and a byte compare would answer three.
fn utf8_separator(sep: &str, temps: &mut TempCounter, ir: &mut String) -> (String, String) {
    let buffer = temps.next();
    ir.push_str(&format!("  %{buffer} = alloca [4 x i8]\n"));
    let lead_bits = temps.next();
    ir.push_str(&format!("  %{lead_bits} = ashr i32 %{sep}, 18\n"));
    let third = temps.next();
    ir.push_str(&format!("  %{third} = ashr i32 %{sep}, 12\n"));
    let third_bits = temps.next();
    ir.push_str(&format!("  %{third_bits} = and i32 %{third}, 63\n"));
    let second = temps.next();
    ir.push_str(&format!("  %{second} = ashr i32 %{sep}, 6\n"));
    let second_bits = temps.next();
    ir.push_str(&format!("  %{second_bits} = and i32 %{second}, 63\n"));
    let last_bits = temps.next();
    ir.push_str(&format!("  %{last_bits} = and i32 %{sep}, 63\n"));
    let ascii = temps.next();
    ir.push_str(&format!("  %{ascii} = icmp ult i32 %{sep}, 128\n"));
    let two = temps.next();
    ir.push_str(&format!("  %{two} = icmp slt i32 %{sep}, 2048\n"));
    let three = temps.next();
    ir.push_str(&format!("  %{three} = icmp slt i32 %{sep}, 65536\n"));
    // The lead byte each width carries, picked from the width itself: `0xxxxxxx`
    // for one byte, `110xxxxx`/`1110xxxx`/`11110xxx` above it.
    let lead_two = temps.next();
    ir.push_str(&format!("  %{lead_two} = or i32 %{second_bits}, 192\n"));
    let lead_three = temps.next();
    ir.push_str(&format!("  %{lead_three} = or i32 %{third_bits}, 224\n"));
    let lead_four = temps.next();
    ir.push_str(&format!("  %{lead_four} = or i32 %{lead_bits}, 240\n"));
    let wide_lead = temps.next();
    ir.push_str(&format!("  %{wide_lead} = select i1 %{three}, i32 %{lead_three}, i32 %{lead_four}\n"));
    let narrower = temps.next();
    ir.push_str(&format!("  %{narrower} = select i1 %{two}, i32 %{lead_two}, i32 %{wide_lead}\n"));
    let lead = temps.next();
    ir.push_str(&format!("  %{lead} = select i1 %{ascii}, i32 %{sep}, i32 %{narrower}\n"));
    let lead_byte = temps.next();
    ir.push_str(&format!("  %{lead_byte} = trunc i32 %{lead} to i8\n"));
    ir.push_str(&format!("  store i8 %{lead_byte}, ptr %{buffer}\n"));
    // The second byte is the last one for a two-byte sequence, the middle one for
    // three and the first payload byte for four; the third is the last one for
    // three and the middle one for four; the fourth is always last.
    let inside = temps.next();
    ir.push_str(&format!("  %{inside} = select i1 %{three}, i32 %{second_bits}, i32 %{third_bits}\n"));
    let early = temps.next();
    ir.push_str(&format!("  %{early} = select i1 %{two}, i32 %{last_bits}, i32 %{inside}\n"));
    let second_byte = temps.next();
    ir.push_str(&format!("  %{second_byte} = or i32 %{early}, 128\n"));
    let second_slot = temps.next();
    ir.push_str(&format!("  %{second_slot} = getelementptr i8, ptr %{buffer}, i64 1\n"));
    let second_narrow = temps.next();
    ir.push_str(&format!("  %{second_narrow} = trunc i32 %{second_byte} to i8\n"));
    ir.push_str(&format!("  store i8 %{second_narrow}, ptr %{second_slot}\n"));
    let late = temps.next();
    ir.push_str(&format!("  %{late} = select i1 %{three}, i32 %{last_bits}, i32 %{second_bits}\n"));
    let third_byte = temps.next();
    ir.push_str(&format!("  %{third_byte} = or i32 %{late}, 128\n"));
    let third_slot = temps.next();
    ir.push_str(&format!("  %{third_slot} = getelementptr i8, ptr %{buffer}, i64 2\n"));
    let third_narrow = temps.next();
    ir.push_str(&format!("  %{third_narrow} = trunc i32 %{third_byte} to i8\n"));
    ir.push_str(&format!("  store i8 %{third_narrow}, ptr %{third_slot}\n"));
    let fourth_byte = temps.next();
    ir.push_str(&format!("  %{fourth_byte} = or i32 %{last_bits}, 128\n"));
    let fourth_slot = temps.next();
    ir.push_str(&format!("  %{fourth_slot} = getelementptr i8, ptr %{buffer}, i64 3\n"));
    let fourth_narrow = temps.next();
    ir.push_str(&format!("  %{fourth_narrow} = trunc i32 %{fourth_byte} to i8\n"));
    ir.push_str(&format!("  store i8 %{fourth_narrow}, ptr %{fourth_slot}\n"));
    let width3 = temps.next();
    ir.push_str(&format!("  %{width3} = select i1 %{three}, i64 3, i64 4\n"));
    let width2 = temps.next();
    ir.push_str(&format!("  %{width2} = select i1 %{two}, i64 2, i64 %{width3}\n"));
    let width = temps.next();
    ir.push_str(&format!("  %{width} = select i1 %{ascii}, i64 1, i64 %{width2}\n"));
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
    ir.push_str(&format!("  store i64 0, ptr %{index}\n"));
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
    ir.push_str(&format!("  br label %{head}\n"));

    ir.push_str(&format!("{head}:\n"));
    let at = temps.next();
    ir.push_str(&format!("  %{at} = load i64, ptr %{index}\n"));
    let more = temps.next();
    ir.push_str(&format!("  %{more} = icmp ult i64 %{at}, {len}\n"));
    ir.push_str(&format!("  br i1 %{more}, label %{body}, label %{done}\n"));

    // The lead byte's width: 1 below 0x80, 2 for C2..=DF, 3 for E0..=EF, 4 for
    // F0..=F4, and nothing else — C0 and C1 are the two-byte encodings of ASCII
    // (overlong), and F5..=FD start scalars past U+10FFFF.
    ir.push_str(&format!("{body}:\n"));
    ir.push_str(&format!("  store i64 %{at}, ptr %{sequence}\n"));
    let here = temps.next();
    ir.push_str(&format!("  %{here} = getelementptr i8, ptr {data}, i64 %{at}\n"));
    let raw_lead = temps.next();
    ir.push_str(&format!("  %{raw_lead} = load i8, ptr %{here}\n"));
    let b0 = temps.next();
    ir.push_str(&format!("  %{b0} = zext i8 %{raw_lead} to i32\n"));
    ir.push_str(&format!("  store i32 %{b0}, ptr %{lead}\n"));
    let ascii = temps.next();
    ir.push_str(&format!("  %{ascii} = icmp ult i32 %{b0}, 128\n"));
    let ge2 = temps.next();
    ir.push_str(&format!("  %{ge2} = icmp uge i32 %{b0}, 194\n"));
    let le2 = temps.next();
    ir.push_str(&format!("  %{le2} = icmp ule i32 %{b0}, 223\n"));
    let is2 = temps.next();
    ir.push_str(&format!("  %{is2} = and i1 %{ge2}, %{le2}\n"));
    let ge3 = temps.next();
    ir.push_str(&format!("  %{ge3} = icmp uge i32 %{b0}, 224\n"));
    let le3 = temps.next();
    ir.push_str(&format!("  %{le3} = icmp ule i32 %{b0}, 239\n"));
    let is3 = temps.next();
    ir.push_str(&format!("  %{is3} = and i1 %{ge3}, %{le3}\n"));
    let ge4 = temps.next();
    ir.push_str(&format!("  %{ge4} = icmp uge i32 %{b0}, 240\n"));
    let le4 = temps.next();
    ir.push_str(&format!("  %{le4} = icmp ule i32 %{b0}, 244\n"));
    let is4 = temps.next();
    ir.push_str(&format!("  %{is4} = and i1 %{ge4}, %{le4}\n"));
    let w2 = temps.next();
    ir.push_str(&format!("  %{w2} = select i1 %{is2}, i32 2, i32 0\n"));
    let w3 = temps.next();
    ir.push_str(&format!("  %{w3} = select i1 %{is3}, i32 3, i32 %{w2}\n"));
    let w4 = temps.next();
    ir.push_str(&format!("  %{w4} = select i1 %{is4}, i32 4, i32 %{w3}\n"));
    let w = temps.next();
    ir.push_str(&format!("  %{w} = select i1 %{ascii}, i32 1, i32 %{w4}\n"));
    ir.push_str(&format!("  store i32 %{w}, ptr %{width}\n"));
    let leadless = temps.next();
    ir.push_str(&format!("  %{leadless} = icmp eq i32 %{w}, 0\n"));
    let start = temps.next();
    ir.push_str(&format!("  %{start} = add i64 %{at}, 1\n"));
    ir.push_str(&format!("  store i64 %{start}, ptr %{cursor}\n"));
    let left = temps.next();
    ir.push_str(&format!("  %{left} = sub i32 %{w}, 1\n"));
    ir.push_str(&format!("  store i32 %{left}, ptr %{owed}\n"));
    ir.push_str(&format!("  br i1 %{leadless}, label %{fail_lead}, label %{next_byte}\n"));

    ir.push_str(&format!("{next_byte}:\n"));
    let owing = temps.next();
    ir.push_str(&format!("  %{owing} = load i32, ptr %{owed}\n"));
    let wants = temps.next();
    ir.push_str(&format!("  %{wants} = icmp sgt i32 %{owing}, 0\n"));
    ir.push_str(&format!("  br i1 %{wants}, label %{check}, label %{advance}\n"));

    ir.push_str(&format!("{check}:\n"));
    let cur = temps.next();
    ir.push_str(&format!("  %{cur} = load i64, ptr %{cursor}\n"));
    let past = temps.next();
    ir.push_str(&format!("  %{past} = icmp uge i64 %{cur}, {len}\n"));
    ir.push_str(&format!("  br i1 %{past}, label %{incomplete}, label %{read}\n"));

    ir.push_str(&format!("{read}:\n"));
    let address = temps.next();
    ir.push_str(&format!("  %{address} = getelementptr i8, ptr {data}, i64 %{cur}\n"));
    let raw_next = temps.next();
    ir.push_str(&format!("  %{raw_next} = load i8, ptr %{address}\n"));
    let nb = temps.next();
    ir.push_str(&format!("  %{nb} = zext i8 %{raw_next} to i32\n"));
    let top = temps.next();
    ir.push_str(&format!("  %{top} = and i32 %{nb}, 192\n"));
    let continuation = temps.next();
    ir.push_str(&format!("  %{continuation} = icmp eq i32 %{top}, 128\n"));
    ir.push_str(&format!("  br i1 %{continuation}, label %{pair}, label %{fail_byte}\n"));

    // The second byte of a three- or four-byte sequence carries the pair rule
    // that no later byte can repair: `E0` must be followed by `A0..=BF` (below it
    // is an overlong form), `ED` by `80..=9F` (above it is a surrogate), `F0` by
    // `90..=BF` (below it is an overlong form) and `F4` by `80..=8F` (above it is
    // past U+10FFFF). Every other second byte in a sequence is 0x80..=0xBF.
    ir.push_str(&format!("{pair}:\n"));
    let seq = temps.next();
    ir.push_str(&format!("  %{seq} = load i64, ptr %{sequence}\n"));
    let second_at = temps.next();
    ir.push_str(&format!("  %{second_at} = add i64 %{seq}, 1\n"));
    let second = temps.next();
    ir.push_str(&format!("  %{second} = icmp eq i64 %{cur}, %{second_at}\n"));
    let wide = temps.next();
    ir.push_str(&format!("  %{wide} = load i32, ptr %{width}\n"));
    let three_or_four = temps.next();
    ir.push_str(&format!("  %{three_or_four} = icmp uge i32 %{wide}, 3\n"));
    let tested = temps.next();
    ir.push_str(&format!("  %{tested} = and i1 %{second}, %{three_or_four}\n"));
    let rule = temps.next();
    let checked = temps.next();
    ir.push_str(&format!("  br i1 %{tested}, label %{rule}, label %{step}\n"));

    ir.push_str(&format!("{rule}:\n"));
    let lead_again = temps.next();
    ir.push_str(&format!("  %{lead_again} = load i32, ptr %{lead}\n"));
    // E0 A0..=BF, ED 80..=9F
    let e0 = temps.next();
    ir.push_str(&format!("  %{e0} = icmp eq i32 %{lead_again}, 224\n"));
    let below_a0 = temps.next();
    ir.push_str(&format!("  %{below_a0} = icmp ult i32 %{nb}, 160\n"));
    let e0_bad = temps.next();
    ir.push_str(&format!("  %{e0_bad} = and i1 %{e0}, %{below_a0}\n"));
    let ed = temps.next();
    ir.push_str(&format!("  %{ed} = icmp eq i32 %{lead_again}, 237\n"));
    let above_9f = temps.next();
    ir.push_str(&format!("  %{above_9f} = icmp ugt i32 %{nb}, 159\n"));
    let ed_bad = temps.next();
    ir.push_str(&format!("  %{ed_bad} = and i1 %{ed}, %{above_9f}\n"));
    // F0 90..=BF, F4 80..=8F
    let f0 = temps.next();
    ir.push_str(&format!("  %{f0} = icmp eq i32 %{lead_again}, 240\n"));
    let below_90 = temps.next();
    ir.push_str(&format!("  %{below_90} = icmp ult i32 %{nb}, 144\n"));
    let f0_bad = temps.next();
    ir.push_str(&format!("  %{f0_bad} = and i1 %{f0}, %{below_90}\n"));
    let f4 = temps.next();
    ir.push_str(&format!("  %{f4} = icmp eq i32 %{lead_again}, 244\n"));
    let above_8f = temps.next();
    ir.push_str(&format!("  %{above_8f} = icmp ugt i32 %{nb}, 143\n"));
    let f4_bad = temps.next();
    ir.push_str(&format!("  %{f4_bad} = and i1 %{f4}, %{above_8f}\n"));
    let bad_three = temps.next();
    ir.push_str(&format!("  %{bad_three} = or i1 %{e0_bad}, %{ed_bad}\n"));
    let bad_four = temps.next();
    ir.push_str(&format!("  %{bad_four} = or i1 %{f0_bad}, %{f4_bad}\n"));
    ir.push_str(&format!("  %{checked} = or i1 %{bad_three}, %{bad_four}\n"));
    ir.push_str(&format!("  br i1 %{checked}, label %{fail_pair}, label %{step}\n"));

    ir.push_str(&format!("{step}:\n"));
    let fewer = temps.next();
    ir.push_str(&format!("  %{fewer} = load i32, ptr %{owed}\n"));
    let reduced = temps.next();
    ir.push_str(&format!("  %{reduced} = sub i32 %{fewer}, 1\n"));
    ir.push_str(&format!("  store i32 %{reduced}, ptr %{owed}\n"));
    let following = temps.next();
    ir.push_str(&format!("  %{following} = add i64 %{cur}, 1\n"));
    ir.push_str(&format!("  store i64 %{following}, ptr %{cursor}\n"));
    ir.push_str(&format!("  br label %{next_byte}\n"));

    ir.push_str(&format!("{advance}:\n"));
    let span = temps.next();
    ir.push_str(&format!("  %{span} = load i32, ptr %{width}\n"));
    let widened = temps.next();
    ir.push_str(&format!("  %{widened} = sext i32 %{span} to i64\n"));
    let forward = temps.next();
    ir.push_str(&format!("  %{forward} = add i64 %{at}, %{widened}\n"));
    ir.push_str(&format!("  store i64 %{forward}, ptr %{index}\n"));
    ir.push_str(&format!("  br label %{head}\n"));

    // Each failure answers `((valid_up_to + 1) << 3) | error_len` from the
    // sequence's own start, so the walk's cursor never has to be undone.
    let answer = temps.next();
    ir.push_str(&format!("{fail_lead}:\n"));
    let lead_word = temps.next();
    ir.push_str(&format!("  %{lead_word} = load i64, ptr %{sequence}\n"));
    let lead_answer = packed_answer(&lead_word, "1", temps, ir);
    ir.push_str(&format!("  br label %{end}\n"));

    ir.push_str(&format!("{fail_pair}:\n"));
    let pair_word = temps.next();
    ir.push_str(&format!("  %{pair_word} = load i64, ptr %{sequence}\n"));
    let pair_answer = packed_answer(&pair_word, "1", temps, ir);
    ir.push_str(&format!("  br label %{end}\n"));

    ir.push_str(&format!("{fail_byte}:\n"));
    let byte_word = temps.next();
    ir.push_str(&format!("  %{byte_word} = load i64, ptr %{sequence}\n"));
    let offset = temps.next();
    ir.push_str(&format!("  %{offset} = sub i64 %{cur}, %{byte_word}\n"));
    let byte_answer = packed_answer(&byte_word, &format!("%{offset}"), temps, ir);
    ir.push_str(&format!("  br label %{end}\n"));

    ir.push_str(&format!("{incomplete}:\n"));
    let short_word = temps.next();
    ir.push_str(&format!("  %{short_word} = load i64, ptr %{sequence}\n"));
    let short_answer = packed_answer(&short_word, "0", temps, ir);
    ir.push_str(&format!("  br label %{end}\n"));

    ir.push_str(&format!("{done}:\n"));
    ir.push_str(&format!("  br label %{end}\n"));

    ir.push_str(&format!("{end}:\n"));
    ir.push_str(&format!(
        "  %{answer} = phi i64 [ %{lead_answer}, %{fail_lead} ], [ %{pair_answer}, %{fail_pair} ], [ %{byte_answer}, %{fail_byte} ], [ %{short_answer}, %{incomplete} ], [ 0, %{done} ]\n"
    ));
    Ok(format!("%{answer}"))
}

/// The packed `Utf8Error` word for a failure whose sequence starts at
/// `valid_up_to` (`%sequence`): `((valid_up_to + 1) << 3) | error_len`. The
/// `+ 1` keeps a failure at offset 0 from reading as the success `0`.
fn packed_answer(valid_up_to: &str, error_len: &str, temps: &mut TempCounter, ir: &mut String) -> String {
    let ended = temps.next();
    ir.push_str(&format!("  %{ended} = add i64 %{valid_up_to}, 1\n"));
    let shifted = temps.next();
    ir.push_str(&format!("  %{shifted} = shl i64 %{ended}, 3\n"));
    let answer = temps.next();
    ir.push_str(&format!("  %{answer} = or i64 %{shifted}, {error_len}\n"));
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
    ir.push_str(&format!("  store {} {named}, ptr %l{}\n", item.llvm(dest_ty), dest.0));
}


/// An `Option<&str>` value built from the two words of a segment.
///
/// The option *is* that pair: its `None` is the null data word, a pattern no
/// reference has, so nothing sits beside the pointer and the length.
fn option_of_str(ir: &mut String, temps: &mut TempCounter, option: &str, data: &str, len: &str) -> String {
    let pair = temps.next();
    ir.push_str(&format!("  %{pair} = insertvalue {option} zeroinitializer, ptr {data}, 0\n"));
    let full = temps.next();
    ir.push_str(&format!("  %{full} = insertvalue {option} %{pair}, i64 {len}, 1\n"));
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
    ir.push_str(&format!("  %{word} = load {ty}, ptr %{word_at}\n"));
    format!("%{word}")
}

/// A copy of one `&str` with a NUL after it: what `execvp` and `setenv` take.
/// The description keeps these for as long as the command lives, so a borrow the
/// caller made cannot be left dangling by its own end.
fn copy_cstr(ir: &mut String, temps: &mut TempCounter, data: &str, len: &str) -> String {
    let room = temps.next();
    ir.push_str(&format!("  %{room} = add i64 {len}, 1\n"));
    let buffer = temps.next();
    ir.push_str(&format!("  %{buffer} = call ptr @malloc(i64 %{room})\n"));
    ir.push_str(&format!(
        "  call void @llvm.memcpy.p0.p0.i64(ptr %{buffer}, ptr {data}, i64 {len}, i1 false)\n"
    ));
    let end = temps.next();
    ir.push_str(&format!("  %{end} = getelementptr i8, ptr %{buffer}, i64 {len}\n"));
    ir.push_str(&format!("  store i8 0, ptr %{end}\n"));
    format!("%{buffer}")
}

/// One word of the command's description, by its offset in the block.
fn store_word(ir: &mut String, temps: &mut TempCounter, base: &str, offset: i64, ty: &str, value: &str) {
    let address = temps.next();
    ir.push_str(&format!("  %{address} = getelementptr inbounds i8, ptr {base}, i64 {offset}\n"));
    ir.push_str(&format!("  store {ty} {value}, ptr %{address}\n"));
}

fn load_word(ir: &mut String, temps: &mut TempCounter, base: &str, offset: i64, ty: &str) -> String {
    let address = temps.next();
    ir.push_str(&format!("  %{address} = getelementptr inbounds i8, ptr {base}, i64 {offset}\n"));
    let word = temps.next();
    ir.push_str(&format!("  %{word} = load {ty}, ptr %{address}\n"));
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
    ir.push_str(&format!("  %{full} = icmp uge i64 {count}, {MAX_ENV}\n"));
    let (skip, body, join) = (temps.label(), temps.label(), temps.label());
    ir.push_str(&format!("  br i1 %{full}, label %{skip}, label %{body}\n"));
    ir.push_str(&format!("{body}:\n"));
    let key = copy_cstr(ir, temps, key, key_len);
    let value = copy_cstr(ir, temps, value, value_len);
    let offset = temps.next();
    ir.push_str(&format!("  %{offset} = mul i64 {count}, 32\n"));
    let record = temps.next();
    ir.push_str(&format!("  %{record} = getelementptr i8, ptr {base}, i64 %{offset}\n"));
    let slot = temps.next();
    ir.push_str(&format!("  %{slot} = getelementptr i8, ptr %{record}, i64 {SPEC_ENV}\n"));
    let key_at = temps.next();
    ir.push_str(&format!("  %{key_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 0\n"));
    ir.push_str(&format!("  store ptr {key}, ptr %{key_at}\n"));
    let key_len_at = temps.next();
    ir.push_str(&format!("  %{key_len_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 1\n"));
    ir.push_str(&format!("  store i64 {key_len}, ptr %{key_len_at}\n"));
    let value_at = temps.next();
    ir.push_str(&format!("  %{value_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 2\n"));
    ir.push_str(&format!("  store ptr {value}, ptr %{value_at}\n"));
    let value_len_at = temps.next();
    ir.push_str(&format!("  %{value_len_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 3\n"));
    ir.push_str(&format!("  store i64 {value_len}, ptr %{value_len_at}\n"));
    let advanced = temps.next();
    ir.push_str(&format!("  %{advanced} = add i64 {count}, 1\n"));
    store_word(ir, temps, base, SPEC_ENV_COUNT, "i64", &format!("%{advanced}"));
    ir.push_str(&format!("  br label %{join}\n"));
    ir.push_str(&format!("{skip}:\n"));
    ir.push_str(&format!("  br label %{join}\n"));
    ir.push_str(&format!("{join}:\n"));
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
    ir.push_str(&format!("  store i64 0, ptr %{index}\n"));
    let (head, body, join) = (temps.label(), temps.label(), temps.label());
    ir.push_str(&format!("  br label %{head}\n"));
    ir.push_str(&format!("{head}:\n"));
    let at = temps.next();
    ir.push_str(&format!("  %{at} = load i64, ptr %{index}\n"));
    let past = temps.next();
    ir.push_str(&format!("  %{past} = icmp uge i64 %{at}, {count}\n"));
    ir.push_str(&format!("  br i1 %{past}, label %{join}, label %{body}\n"));
    ir.push_str(&format!("{body}:\n"));
    let offset = temps.next();
    ir.push_str(&format!("  %{offset} = mul i64 %{at}, {stride}\n"));
    let record = temps.next();
    ir.push_str(&format!("  %{record} = getelementptr i8, ptr {spec}, i64 %{offset}\n"));
    for word in words {
        let word_at = temps.next();
        ir.push_str(&format!("  %{word_at} = getelementptr i8, ptr %{record}, i64 {}\n", first_at + word));
        let held = temps.next();
        ir.push_str(&format!("  %{held} = load ptr, ptr %{word_at}\n"));
        ir.push_str(&format!("  call void @free(ptr %{held})\n"));
    }
    let advanced = temps.next();
    ir.push_str(&format!("  %{advanced} = add i64 %{at}, 1\n"));
    ir.push_str(&format!("  store i64 %{advanced}, ptr %{index}\n"));
    ir.push_str(&format!("  br label %{head}\n"));
    ir.push_str(&format!("{join}:\n"));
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
    ir.push_str(&format!("  %{full} = icmp uge i64 {count}, {MAX_ARGS}\n"));
    let (skip, body, join) = (temps.label(), temps.label(), temps.label());
    ir.push_str(&format!("  br i1 %{full}, label %{skip}, label %{body}\n"));
    ir.push_str(&format!("{body}:\n"));
    let copied = copy_cstr(ir, temps, data, len);
    let offset = temps.next();
    ir.push_str(&format!("  %{offset} = mul i64 {count}, 16\n"));
    let record = temps.next();
    ir.push_str(&format!("  %{record} = getelementptr i8, ptr {base}, i64 %{offset}\n"));
    let slot = temps.next();
    ir.push_str(&format!("  %{slot} = getelementptr i8, ptr %{record}, i64 {SPEC_ARGS}\n"));
    let pointer_at = temps.next();
    ir.push_str(&format!("  %{pointer_at} = getelementptr inbounds {{ ptr, i64 }}, ptr %{slot}, i32 0, i32 0\n"));
    ir.push_str(&format!("  store ptr {copied}, ptr %{pointer_at}\n"));
    let length_at = temps.next();
    ir.push_str(&format!("  %{length_at} = getelementptr inbounds {{ ptr, i64 }}, ptr %{slot}, i32 0, i32 1\n"));
    ir.push_str(&format!("  store i64 {len}, ptr %{length_at}\n"));
    let advanced = temps.next();
    ir.push_str(&format!("  %{advanced} = add i64 {count}, 1\n"));
    store_word(ir, temps, base, SPEC_ARGS_COUNT, "i64", &format!("%{advanced}"));
    ir.push_str(&format!("  br label %{join}\n"));
    ir.push_str(&format!("{skip}:\n"));
    ir.push_str(&format!("  br label %{join}\n"));
    ir.push_str(&format!("{join}:\n"));
    Ok(())
}

/// The argument vector `execvp` takes: the program, then every word the
/// description holds, then a null.
fn build_argv(ir: &mut String, temps: &mut TempCounter, spec: &str, program: &str, count: &str) -> String {
    let words = temps.next();
    ir.push_str(&format!("  %{words} = add i64 {count}, 2\n"));
    let bytes = temps.next();
    ir.push_str(&format!("  %{bytes} = mul i64 %{words}, 8\n"));
    let argv = temps.next();
    ir.push_str(&format!("  %{argv} = call ptr @malloc(i64 %{bytes})\n"));
    ir.push_str(&format!("  store ptr {program}, ptr %{argv}\n"));
    let index = temps.slot("i64");
    ir.push_str(&format!("  store i64 0, ptr %{index}\n"));
    let (copy_head, copy_body, copy_done) = (temps.label(), temps.label(), temps.label());
    ir.push_str(&format!("  br label %{copy_head}\n"));
    ir.push_str(&format!("{copy_head}:\n"));
    let at = temps.next();
    ir.push_str(&format!("  %{at} = load i64, ptr %{index}\n"));
    let past = temps.next();
    ir.push_str(&format!("  %{past} = icmp uge i64 %{at}, {count}\n"));
    ir.push_str(&format!("  br i1 %{past}, label %{copy_done}, label %{copy_body}\n"));
    ir.push_str(&format!("{copy_body}:\n"));
    let slot = temps.next();
    ir.push_str(&format!("  %{slot} = mul i64 %{at}, 16\n"));
    let record = temps.next();
    ir.push_str(&format!("  %{record} = getelementptr i8, ptr {spec}, i64 %{slot}\n"));
    let word_at = temps.next();
    ir.push_str(&format!("  %{word_at} = getelementptr i8, ptr %{record}, i64 {SPEC_ARGS}\n"));
    let word = temps.next();
    ir.push_str(&format!("  %{word} = load ptr, ptr %{word_at}\n"));
    let target = temps.next();
    ir.push_str(&format!("  %{target} = add i64 %{at}, 1\n"));
    let target_at = temps.next();
    ir.push_str(&format!("  %{target_at} = getelementptr ptr, ptr %{argv}, i64 %{target}\n"));
    ir.push_str(&format!("  store ptr %{word}, ptr %{target_at}\n"));
    let advanced = temps.next();
    ir.push_str(&format!("  %{advanced} = add i64 %{at}, 1\n"));
    ir.push_str(&format!("  store i64 %{advanced}, ptr %{index}\n"));
    ir.push_str(&format!("  br label %{copy_head}\n"));
    ir.push_str(&format!("{copy_done}:\n"));
    let tail = temps.next();
    ir.push_str(&format!("  %{tail} = add i64 {count}, 1\n"));
    let tail_at = temps.next();
    ir.push_str(&format!("  %{tail_at} = getelementptr ptr, ptr %{argv}, i64 %{tail}\n"));
    ir.push_str(&format!("  store ptr null, ptr %{tail_at}\n"));
    format!("%{argv}")
}

/// The child's own environment: every pair the description holds is set, and a
/// pair whose value pointer is null is removed instead — which is what
/// `Command::env_remove` records.
fn write_child_env(ir: &mut String, temps: &mut TempCounter, spec: &str, env_count: &str) {
    let env_index = temps.slot("i64");
    ir.push_str(&format!("  store i64 0, ptr %{env_index}\n"));
    let (env_head, env_body, env_done, env_remove, env_join) =
        (temps.label(), temps.label(), temps.label(), temps.label(), temps.label());
    ir.push_str(&format!("  br label %{env_head}\n"));
    ir.push_str(&format!("{env_head}:\n"));
    let env_at = temps.next();
    ir.push_str(&format!("  %{env_at} = load i64, ptr %{env_index}\n"));
    let env_past = temps.next();
    ir.push_str(&format!("  %{env_past} = icmp uge i64 %{env_at}, {env_count}\n"));
    ir.push_str(&format!("  br i1 %{env_past}, label %{env_done}, label %{env_body}\n"));
    ir.push_str(&format!("{env_body}:\n"));
    let env_offset = temps.next();
    ir.push_str(&format!("  %{env_offset} = mul i64 %{env_at}, 32\n"));
    let env_record = temps.next();
    ir.push_str(&format!("  %{env_record} = getelementptr i8, ptr {spec}, i64 %{env_offset}\n"));
    let env_slot = temps.next();
    ir.push_str(&format!("  %{env_slot} = getelementptr i8, ptr %{env_record}, i64 {SPEC_ENV}\n"));
    let key = temps.next();
    ir.push_str(&format!("  %{key} = load ptr, ptr %{env_slot}\n"));
    let value_at = temps.next();
    ir.push_str(&format!("  %{value_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{env_slot}, i32 0, i32 2\n"));
    let value = temps.next();
    ir.push_str(&format!("  %{value} = load ptr, ptr %{value_at}\n"));
    let removal = temps.next();
    ir.push_str(&format!("  %{removal} = icmp eq ptr %{value}, null\n"));
    ir.push_str(&format!("  br i1 %{removal}, label %{env_remove}, label %{env_join}\n"));
    ir.push_str(&format!("{env_remove}:\n"));
    ir.push_str(&format!("  call i32 @unsetenv(ptr %{key})\n"));
    let removed = temps.next();
    ir.push_str(&format!("  br label %{removed}\n"));
    ir.push_str(&format!("{removed}:\n"));
    let (env_set, env_next) = (temps.label(), temps.label());
    ir.push_str(&format!("  br label %{env_next}\n"));
    ir.push_str(&format!("{env_join}:\n"));
    ir.push_str(&format!("  br label %{env_set}\n"));
    ir.push_str(&format!("{env_set}:\n"));
    ir.push_str(&format!("  call i32 @setenv(ptr %{key}, ptr %{value}, i32 1)\n"));
    ir.push_str(&format!("  br label %{env_next}\n"));
    ir.push_str(&format!("{env_next}:\n"));
    let env_advanced = temps.next();
    ir.push_str(&format!("  %{env_advanced} = add i64 %{env_at}, 1\n"));
    ir.push_str(&format!("  store i64 %{env_advanced}, ptr %{env_index}\n"));
    ir.push_str(&format!("  br label %{env_head}\n"));
    ir.push_str(&format!("{env_done}:\n"));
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
    ir.push_str(&format!("  %{full} = icmp uge i64 {count}, {MAX_ENV}\n"));
    let (skip, body, join) = (temps.label(), temps.label(), temps.label());
    ir.push_str(&format!("  br i1 %{full}, label %{skip}, label %{body}\n"));
    ir.push_str(&format!("{body}:\n"));
    let key = copy_cstr(ir, temps, key, key_len);
    let offset = temps.next();
    ir.push_str(&format!("  %{offset} = mul i64 {count}, 32\n"));
    let record = temps.next();
    ir.push_str(&format!("  %{record} = getelementptr i8, ptr {base}, i64 %{offset}\n"));
    let slot = temps.next();
    ir.push_str(&format!("  %{slot} = getelementptr i8, ptr %{record}, i64 {SPEC_ENV}\n"));
    let key_at = temps.next();
    ir.push_str(&format!("  %{key_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 0\n"));
    ir.push_str(&format!("  store ptr {key}, ptr %{key_at}\n"));
    let key_len_at = temps.next();
    ir.push_str(&format!("  %{key_len_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 1\n"));
    ir.push_str(&format!("  store i64 {key_len}, ptr %{key_len_at}\n"));
    let value_at = temps.next();
    ir.push_str(&format!("  %{value_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 2\n"));
    ir.push_str(&format!("  store ptr null, ptr %{value_at}\n"));
    let value_len_at = temps.next();
    ir.push_str(&format!("  %{value_len_at} = getelementptr inbounds {{ ptr, i64, ptr, i64 }}, ptr %{slot}, i32 0, i32 3\n"));
    ir.push_str(&format!("  store i64 0, ptr %{value_len_at}\n"));
    let advanced = temps.next();
    ir.push_str(&format!("  %{advanced} = add i64 {count}, 1\n"));
    store_word(ir, temps, base, SPEC_ENV_COUNT, "i64", &format!("%{advanced}"));
    ir.push_str(&format!("  br label %{join}\n"));
    ir.push_str(&format!("{skip}:\n"));
    ir.push_str(&format!("  br label %{join}\n"));
    ir.push_str(&format!("{join}:\n"));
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
    ir.push_str(&format!("  %{inherited} = icmp eq i64 {mode}, 0\n"));
    let (skip, open_bb, join) = (temps.label(), temps.label(), temps.label());
    ir.push_str(&format!("  br i1 %{inherited}, label %{skip}, label %{open_bb}\n"));
    ir.push_str(&format!("{open_bb}:\n"));
    let null_fd = open_dev_null(ir, temps);
    ir.push_str(&format!("  call i32 @dup2(i32 {null_fd}, i32 {descriptor})\n"));
    ir.push_str(&format!("  call i32 @close(i32 {null_fd})\n"));
    ir.push_str(&format!("  br label %{join}\n"));
    ir.push_str(&format!("{skip}:\n"));
    ir.push_str(&format!("  br label %{join}\n"));
    ir.push_str(&format!("{join}:\n"));
    Ok(())
}

/// `/dev/null`, opened for reading: the descriptor a `null()` stream and an
/// `output` call's stdin are both pointed at.
fn open_dev_null(ir: &mut String, temps: &mut TempCounter) -> String {
    let devnull = temps.slot("[10 x i8]");
    let devnull_at = temps.next();
    ir.push_str(&format!("  %{devnull_at} = getelementptr inbounds [10 x i8], ptr %{devnull}, i64 0, i64 0\n"));
    ir.push_str(&format!("  store i64 7815273878500238383, ptr %{devnull_at}\n"));
    let devnull_tail = temps.next();
    ir.push_str(&format!("  %{devnull_tail} = getelementptr i8, ptr %{devnull_at}, i64 8\n"));
    ir.push_str(&format!("  store i16 108, ptr %{devnull_tail}\n"));
    let null_fd = temps.next();
    ir.push_str(&format!("  %{null_fd} = call i32 @open(ptr %{devnull_at}, i32 0, i32 0)\n"));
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
    ir.push_str(&format!("  %{spec} = load ptr, ptr {command}\n"));
    let prog = load_word(ir, temps, &format!("%{spec}"), SPEC_PROGRAM, "ptr");
    let count = load_word(ir, temps, &format!("%{spec}"), SPEC_ARGS_COUNT, "i64");
    let env_count = load_word(ir, temps, &format!("%{spec}"), SPEC_ENV_COUNT, "i64");
    let argv = build_argv(ir, temps, &format!("%{spec}"), &prog, &count);

    let (fail, forked, child, parent, end) =
        (temps.label(), temps.label(), temps.label(), temps.label(), temps.label());
    let pid = temps.next();
    ir.push_str(&format!("  %{pid} = call i32 @fork()\n"));
    let no_child = temps.next();
    ir.push_str(&format!("  %{no_child} = icmp slt i32 %{pid}, 0\n"));
    ir.push_str(&format!("  br i1 %{no_child}, label %{fail}, label %{forked}\n"));

    ir.push_str(&format!("{fail}:\n"));
    // The vector was built before the fork, so a fork that failed hands it back
    // here as well as on the parent's own path.
    ir.push_str(&format!("  call void @free(ptr {argv})\n"));
    store_raw(item, dest, Ty::Int(IntTy::I64), "-1", ir);
    ir.push_str(&format!("  br label %{end}\n"));

    ir.push_str(&format!("{forked}:\n"));
    let is_child = temps.next();
    ir.push_str(&format!("  %{is_child} = icmp eq i32 %{pid}, 0\n"));
    ir.push_str(&format!("  br i1 %{is_child}, label %{child}, label %{parent}\n"));

    ir.push_str(&format!("{child}:\n"));
    for (stream, descriptor) in [(0i64, 0i32), (1, 1), (2, 2)] {
        redirect_stream(ir, temps, &format!("%{spec}"), stream, descriptor)?;
    }
    write_child_env(ir, temps, &format!("%{spec}"), &env_count);
    ir.push_str(&format!("  call i32 @execvp(ptr {prog}, ptr {argv})\n"));
    ir.push_str(&format!("  call void @_exit(i32 127)\n"));
    ir.push_str(&format!("  unreachable\n"));

    ir.push_str(&format!("{parent}:\n"));
    let waited = temps.slot("i32");
    ir.push_str(&format!("  call i32 @waitpid(i32 %{pid}, ptr %{waited}, i32 0)\n"));
    let reported = temps.next();
    ir.push_str(&format!("  %{reported} = load i32, ptr %{waited}\n"));
    let raw_at = temps.next();
    ir.push_str(&format!("  %{raw_at} = getelementptr inbounds {{ i32 }}, ptr {status}, i32 0, i32 0\n"));
    ir.push_str(&format!("  store i32 %{reported}, ptr %{raw_at}\n"));
    // The vector `execvp` was handed is the parent's own block: the child's copy
    // went with the image it replaced, and this one is nobody's once the child is
    // reaped. Without this every `status` call leaked the vector it built.
    ir.push_str(&format!("  call void @free(ptr {argv})\n"));
    store_raw(item, dest, Ty::Int(IntTy::I64), "0", ir);
    ir.push_str(&format!("  br label %{end}\n"));
    ir.push_str(&format!("{end}:\n"));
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
    ir.push_str(&format!("  %{spec} = load ptr, ptr {command}\n"));
    let program = load_word(ir, temps, &format!("%{spec}"), SPEC_PROGRAM, "ptr");
    let count = load_word(ir, temps, &format!("%{spec}"), SPEC_ARGS_COUNT, "i64");
    let env_count = load_word(ir, temps, &format!("%{spec}"), SPEC_ENV_COUNT, "i64");

    let argv = build_argv(ir, temps, &format!("%{spec}"), &program, &count);

    let out_pipe = temps.slot("[2 x i32]");
    let err_pipe = temps.slot("[2 x i32]");
    let made_out = temps.next();
    ir.push_str(&format!("  %{made_out} = call i32 @pipe(ptr %{out_pipe})\n"));
    let made_err = temps.next();
    ir.push_str(&format!("  %{made_err} = call i32 @pipe(ptr %{err_pipe})\n"));
    let out_failed = temps.next();
    ir.push_str(&format!("  %{out_failed} = icmp slt i32 %{made_out}, 0\n"));
    let err_failed = temps.next();
    ir.push_str(&format!("  %{err_failed} = icmp slt i32 %{made_err}, 0\n"));
    let no_pipes = temps.next();
    ir.push_str(&format!("  %{no_pipes} = or i1 %{out_failed}, %{err_failed}\n"));

    let (fail, forking, forked, child, parent, end) = (
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
        temps.label(),
    );
    ir.push_str(&format!("  br i1 %{no_pipes}, label %{fail}, label %{forking}\n"));

    ir.push_str(&format!("{fail}:\n"));
    // The vector was built before the fork, so a fork that failed hands it back
    // here as well as on the parent's own path.
    ir.push_str(&format!("  call void @free(ptr {argv})\n"));
    store_raw(item, dest, Ty::Int(IntTy::I64), "-1", ir);
    ir.push_str(&format!("  br label %{end}\n"));

    ir.push_str(&format!("{forking}:\n"));
    let pid = temps.next();
    ir.push_str(&format!("  %{pid} = call i32 @fork()\n"));
    let no_child = temps.next();
    ir.push_str(&format!("  %{no_child} = icmp slt i32 %{pid}, 0\n"));
    ir.push_str(&format!("  br i1 %{no_child}, label %{fail}, label %{forked}\n"));

    ir.push_str(&format!("{forked}:\n"));
    let is_child = temps.next();
    ir.push_str(&format!("  %{is_child} = icmp eq i32 %{pid}, 0\n"));
    ir.push_str(&format!("  br i1 %{is_child}, label %{child}, label %{parent}\n"));

    // The child: the two write ends become its stdout and stderr, the four
    // descriptors it was handed are closed, its own environment variables are set
    // and the program is executed. Nothing after `execvp` runs but a failure.
    ir.push_str(&format!("{child}:\n"));
    let out_write = load_pipe_end(ir, temps, &out_pipe, 1);
    let err_write = load_pipe_end(ir, temps, &err_pipe, 1);
    ir.push_str(&format!("  call i32 @dup2(i32 {out_write}, i32 1)\n"));
    ir.push_str(&format!("  call i32 @dup2(i32 {err_write}, i32 2)\n"));
    // stdin is `/dev/null`, which is what `output()` is: a child that reads would
    // otherwise take the parent's own input, and rustc's `output` gives it nothing
    // to read.
    let devnull = temps.slot("[10 x i8]");
    let devnull_at = temps.next();
    ir.push_str(&format!("  %{devnull_at} = getelementptr inbounds [10 x i8], ptr %{devnull}, i64 0, i64 0\n"));
    ir.push_str(&format!("  store i64 7815273878500238383, ptr %{devnull_at}\n"));
    let devnull_tail = temps.next();
    ir.push_str(&format!("  %{devnull_tail} = getelementptr i8, ptr %{devnull_at}, i64 8\n"));
    ir.push_str(&format!("  store i16 108, ptr %{devnull_tail}\n"));
    let null_fd = temps.next();
    ir.push_str(&format!("  %{null_fd} = call i32 @open(ptr %{devnull_at}, i32 0, i32 0)\n"));
    ir.push_str(&format!("  call i32 @dup2(i32 %{null_fd}, i32 0)\n"));
    ir.push_str(&format!("  call i32 @close(i32 %{null_fd})\n"));
    for (slot, end) in [(&out_pipe, 0), (&out_pipe, 1), (&err_pipe, 0), (&err_pipe, 1)] {
        let descriptor = load_pipe_end(ir, temps, slot, end);
        ir.push_str(&format!("  call i32 @close(i32 {descriptor})\n"));
    }
    write_child_env(ir, temps, &format!("%{spec}"), &env_count);
    let first = temps.next();
    ir.push_str(&format!("  %{first} = load ptr, ptr {argv}\n"));
    ir.push_str(&format!("  call i32 @execvp(ptr %{first}, ptr {argv})\n"));
    ir.push_str(&format!("  call void @_exit(i32 127)\n"));
    ir.push_str(&format!("  unreachable\n"));

    // The parent: the read ends are drained through `poll` until both report
    // end-of-file, then the child is reaped and its answer written down.
    ir.push_str(&format!("{parent}:\n"));
    let out_read = load_pipe_end(ir, temps, &out_pipe, 0);
    let err_read = load_pipe_end(ir, temps, &err_pipe, 0);
    let out_write_end = load_pipe_end(ir, temps, &out_pipe, 1);
    let err_write_end = load_pipe_end(ir, temps, &err_pipe, 1);
    ir.push_str(&format!("  call i32 @close(i32 {out_write_end})\n"));
    ir.push_str(&format!("  call i32 @close(i32 {err_write_end})\n"));
    let out_buffer = PipeBuffer::start(ir, temps);
    let err_buffer = PipeBuffer::start(ir, temps);
    let watching = temps.slot("[2 x { i32, i16, i16 }]");
    let out_watch = temps.next();
    ir.push_str(&format!("  %{out_watch} = getelementptr inbounds [2 x {{ i32, i16, i16 }}], ptr %{watching}, i64 0, i64 0\n"));
    store_pollfd(ir, temps, &format!("%{out_watch}"), &out_read);
    let err_watch = temps.next();
    ir.push_str(&format!("  %{err_watch} = getelementptr inbounds [2 x {{ i32, i16, i16 }}], ptr %{watching}, i64 0, i64 1\n"));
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
    ir.push_str(&format!("  br label %{poll_head}\n"));
    ir.push_str(&format!("{poll_head}:\n"));
    let ready = temps.next();
    ir.push_str(&format!("  %{ready} = call i32 @poll(ptr %{watching}, i64 2, i32 2000)\n"));
    ir.push_str(&format!("  br label %{out_ready}\n"));
    let streams = [
        (out_watch.clone(), out_ready.clone(), out_read_bb, out_done_bb, err_ready.clone()),
        (err_watch.clone(), err_ready, err_read_bb, err_done_bb, swept.clone()),
    ];
    for (watch, ready_bb, read_bb, done_bb, next_bb) in streams {
        ir.push_str(&format!("{ready_bb}:\n"));
        let revents_at = temps.next();
        ir.push_str(&format!("  %{revents_at} = getelementptr inbounds {{ i32, i16, i16 }}, ptr %{watch}, i32 0, i32 2\n"));
        let revents = temps.next();
        ir.push_str(&format!("  %{revents} = load i16, ptr %{revents_at}\n"));
        let armed = temps.next();
        ir.push_str(&format!("  %{armed} = icmp ne i16 %{revents}, 0\n"));
        ir.push_str(&format!("  br i1 %{armed}, label %{read_bb}, label %{done_bb}\n"));
        ir.push_str(&format!("{read_bb}:\n"));
        let buffer = match watch == out_watch { true => &out_buffer, false => &err_buffer };
        drain_pipe(ir, temps, buffer, &format!("%{watch}"));
        ir.push_str(&format!("  br label %{done_bb}\n"));
        ir.push_str(&format!("{done_bb}:\n"));
        ir.push_str(&format!("  br label %{next_bb}\n"));
    }
    ir.push_str(&format!("{swept}:\n"));
    // A stream is finished when its watch record says so: the drain writes `-1`
    // there at the end of the stream, and `poll` reports nothing for that slot.
    let out_end = watched_descriptor(ir, temps, &format!("%{out_watch}"));
    let err_end = watched_descriptor(ir, temps, &format!("%{err_watch}"));
    let out_closed = temps.next();
    ir.push_str(&format!("  %{out_closed} = icmp slt i32 {out_end}, 0\n"));
    let err_closed = temps.next();
    ir.push_str(&format!("  %{err_closed} = icmp slt i32 {err_end}, 0\n"));
    let both_end = temps.next();
    ir.push_str(&format!("  %{both_end} = and i1 %{out_closed}, %{err_closed}\n"));
    ir.push_str(&format!("  br i1 %{both_end}, label %{drained}, label %{poll_head}\n"));

    ir.push_str(&format!("{drained}:\n"));
    ir.push_str(&format!("  call i32 @close(i32 {out_read})\n"));
    ir.push_str(&format!("  call i32 @close(i32 {err_read})\n"));
    let status = temps.slot("i32");
    ir.push_str(&format!("  call i32 @waitpid(i32 %{pid}, ptr %{status}, i32 0)\n"));
    // The vector `execvp` was handed belongs to this process; the child's copy
    // went with the image it replaced. It is nobody's once the child is reaped.
    ir.push_str(&format!("  call void @free(ptr {argv})\n"));
    let reported = temps.next();
    ir.push_str(&format!("  %{reported} = load i32, ptr %{status}\n"));
    let exit_at = field_pointer(item, output_ty, 0, output, temps, ir)?;
    let raw_at = temps.next();
    ir.push_str(&format!("  %{raw_at} = getelementptr inbounds {{ i32 }}, ptr {exit_at}, i32 0, i32 0\n"));
    ir.push_str(&format!("  store i32 %{reported}, ptr %{raw_at}\n"));
    let out_field = field_pointer(item, output_ty, 1, output, temps, ir)?;
    let stdout = out_buffer.value(ir, temps);
    ir.push_str(&format!("  store {{ ptr, i64, i64 }} {stdout}, ptr {out_field}\n"));
    let err_field = field_pointer(item, output_ty, 2, output, temps, ir)?;
    let stderr = err_buffer.value(ir, temps);
    ir.push_str(&format!("  store {{ ptr, i64, i64 }} {stderr}, ptr {err_field}\n"));
    store_raw(item, dest, Ty::Int(IntTy::I64), "0", ir);
    ir.push_str(&format!("  br label %{end}\n"));
    ir.push_str(&format!("{end}:\n"));
    Ok(())
}

/// The descriptor a watch record is polling: `-1` once its stream ended.
fn watched_descriptor(ir: &mut String, temps: &mut TempCounter, watch: &str) -> String {
    let at = temps.next();
    ir.push_str(&format!("  %{at} = getelementptr inbounds {{ i32, i16, i16 }}, ptr {watch}, i32 0, i32 0\n"));
    let descriptor = temps.next();
    ir.push_str(&format!("  %{descriptor} = load i32, ptr %{at}\n"));
    format!("%{descriptor}")
}

/// One `pollfd` as `poll` takes it: the descriptor, `POLLIN` in its events, and
/// no state of its own.
fn store_pollfd(ir: &mut String, temps: &mut TempCounter, at: &str, descriptor: &str) {
    let first = temps.next();
    ir.push_str(&format!("  %{first} = insertvalue {{ i32, i16, i16 }} zeroinitializer, i32 {descriptor}, 0\n"));
    let second = temps.next();
    ir.push_str(&format!("  %{second} = insertvalue {{ i32, i16, i16 }} %{first}, i16 1, 1\n"));
    ir.push_str(&format!("  store {{ i32, i16, i16 }} %{second}, ptr {at}\n"));
}

/// One end of a pipe, by its index in the `[2 x i32]` a `pipe` call filled.
fn load_pipe_end(ir: &mut String, temps: &mut TempCounter, pipe: &str, end: i32) -> String {
    let at = temps.next();
    ir.push_str(&format!("  %{at} = getelementptr inbounds [2 x i32], ptr %{pipe}, i64 0, i64 {end}\n"));
    let descriptor = temps.next();
    ir.push_str(&format!("  %{descriptor} = load i32, ptr %{at}\n"));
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
        ir.push_str(&format!("  %{room} = call ptr @malloc(i64 {PIPE_CHUNK})\n"));
        ir.push_str(&format!("  store ptr %{room}, ptr %{pointer}\n"));
        ir.push_str(&format!("  store i64 0, ptr %{len}\n"));
        ir.push_str(&format!("  store i64 {PIPE_CHUNK}, ptr %{cap}\n"));
        PipeBuffer { pointer, len, cap }
    }

    /// The three words as one `{ ptr, i64, i64 }` value.
    fn value(&self, ir: &mut String, temps: &mut TempCounter) -> String {
        let held = temps.next();
        ir.push_str(&format!("  %{held} = load ptr, ptr %{}\n", self.pointer));
        let length = temps.next();
        ir.push_str(&format!("  %{length} = load i64, ptr %{}\n", self.len));
        let room = temps.next();
        ir.push_str(&format!("  %{room} = load i64, ptr %{}\n", self.cap));
        let first = temps.next();
        ir.push_str(&format!("  %{first} = insertvalue {{ ptr, i64, i64 }} zeroinitializer, ptr %{held}, 0\n"));
        let second = temps.next();
        ir.push_str(&format!("  %{second} = insertvalue {{ ptr, i64, i64 }} %{first}, i64 %{length}, 1\n"));
        let third = temps.next();
        ir.push_str(&format!("  %{third} = insertvalue {{ ptr, i64, i64 }} %{second}, i64 %{room}, 2\n"));
        format!("%{third}")
    }
}

/// One read from a pipe into its buffer, growing first when there is no room.
/// A read of nothing is the end of the stream: the descriptor in the watch record
/// is set to `-1`, which `poll` never reports and which the loop reads as done.
fn drain_pipe(ir: &mut String, temps: &mut TempCounter, buffer: &PipeBuffer, watch: &String) {
    let length = temps.next();
    ir.push_str(&format!("  %{length} = load i64, ptr %{}\n", buffer.len));
    let room = temps.next();
    ir.push_str(&format!("  %{room} = load i64, ptr %{}\n", buffer.cap));
    let left = temps.next();
    ir.push_str(&format!("  %{left} = sub i64 %{room}, %{length}\n"));
    let tight = temps.next();
    ir.push_str(&format!("  %{tight} = icmp ult i64 %{left}, {PIPE_CHUNK}\n"));
    let (grow, read, join) = (temps.label(), temps.label(), temps.label());
    ir.push_str(&format!("  br i1 %{tight}, label %{grow}, label %{read}\n"));
    ir.push_str(&format!("{grow}:\n"));
    let held = temps.next();
    ir.push_str(&format!("  %{held} = load ptr, ptr %{}\n", buffer.pointer));
    let doubled = temps.next();
    ir.push_str(&format!("  %{doubled} = mul i64 %{room}, 2\n"));
    let grown = temps.next();
    ir.push_str(&format!("  %{grown} = call ptr @realloc(ptr %{held}, i64 %{doubled})\n"));
    ir.push_str(&format!("  store ptr %{grown}, ptr %{}\n", buffer.pointer));
    ir.push_str(&format!("  store i64 %{doubled}, ptr %{}\n", buffer.cap));
    ir.push_str(&format!("  br label %{read}\n"));
    ir.push_str(&format!("{read}:\n"));
    let held = temps.next();
    ir.push_str(&format!("  %{held} = load ptr, ptr %{}\n", buffer.pointer));
    let length = temps.next();
    ir.push_str(&format!("  %{length} = load i64, ptr %{}\n", buffer.len));
    let room = temps.next();
    ir.push_str(&format!("  %{room} = load i64, ptr %{}\n", buffer.cap));
    let destination = temps.next();
    ir.push_str(&format!("  %{destination} = getelementptr i8, ptr %{held}, i64 %{length}\n"));
    let free = temps.next();
    ir.push_str(&format!("  %{free} = sub i64 %{room}, %{length}\n"));
    let descriptor_at = temps.next();
    ir.push_str(&format!("  %{descriptor_at} = getelementptr inbounds {{ i32, i16, i16 }}, ptr {watch}, i32 0, i32 0\n"));
    let descriptor = temps.next();
    ir.push_str(&format!("  %{descriptor} = load i32, ptr %{descriptor_at}\n"));
    let got = temps.next();
    ir.push_str(&format!("  %{got} = call i64 @read(i32 %{descriptor}, ptr %{destination}, i64 %{free})\n"));
    let ended = temps.next();
    ir.push_str(&format!("  %{ended} = icmp slt i64 %{got}, 1\n"));
    let (finish, take, done) = (temps.label(), temps.label(), temps.label());
    ir.push_str(&format!("  br i1 %{ended}, label %{finish}, label %{take}\n"));
    ir.push_str(&format!("{take}:\n"));
    let advanced = temps.next();
    ir.push_str(&format!("  %{advanced} = add i64 %{length}, %{got}\n"));
    ir.push_str(&format!("  store i64 %{advanced}, ptr %{}\n", buffer.len));
    ir.push_str(&format!("  br label %{done}\n"));
    ir.push_str(&format!("{finish}:\n"));
    ir.push_str(&format!("  store i32 -1, ptr %{descriptor_at}\n"));
    ir.push_str(&format!("  br label %{done}\n"));
    ir.push_str(&format!("{done}:\n"));
    ir.push_str(&format!("  br label %{join}\n"));
    ir.push_str(&format!("{join}:\n"));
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
    ir.push_str(&format!("  %{raw_word} = getelementptr inbounds {{ i32 }}, ptr {raw_at}, i32 0, i32 0\n"));
    let raw = temps.next();
    ir.push_str(&format!("  %{raw} = load i32, ptr %{raw_word}\n"));
    let signal = temps.next();
    ir.push_str(&format!("  %{signal} = and i32 %{raw}, 127\n"));
    let exited = temps.next();
    ir.push_str(&format!("  %{exited} = icmp eq i32 %{signal}, 0\n"));
    let shifted = temps.next();
    ir.push_str(&format!("  %{shifted} = lshr i32 %{raw}, 8\n"));
    let code = temps.next();
    ir.push_str(&format!("  %{code} = and i32 %{shifted}, 255\n"));
    Ok((format!("%{exited}"), format!("%{code}")))
}
