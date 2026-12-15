//! The persistent assembler helper: framing, and the parent side.
//!
//! In-process assembly (the `llvm` feature, `inprocess` module) removes the
//! per-module `llc` spawn and its ~53 MB LLVM-init floor, but it puts the
//! compiler's resident set and LLVM's context in **one** process, so the peak
//! becomes their *sum* (BUST-134: `statements@10k` 57 → 98 MB). The `busty-asm`
//! helper keeps LLVM resident in its **own** process, fed one module at a time over
//! a pipe, so the whole-build `ru_maxrss` fold is a *max* of the two processes
//! again while the per-module spawn stays gone.
//!
//! The protocol is a sequence of frames: a one-byte status, a little-endian
//! `u32` length, then the payload. A request carries the module text; a reply
//! carries the object bytes (`status = 0`) or a UTF-8 diagnostic (`status = 1`).
//! Every failure — a broken pipe, an EOF mid-frame, a helper that exited between
//! modules, a read that outlives its deadline — is an error, never a short object.

use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

/// The most a single frame may carry. A compiled module is kilobytes; a frame
/// larger than this is a corrupt stream, not a big object, and is refused rather
/// than allocated.
pub const MAX_FRAME: u32 = 256 * 1024 * 1024;

/// How long the parent waits for one module's reply before killing the helper.
/// LLVM has no per-module hangs in normal builds; a deadline that exceeds this is
/// a broken helper, and hanging the compiler on it is worse than failing it.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);

/// Write one frame: status byte, length, payload, flushed.
pub fn write_frame<W: Write>(out: &mut W, status: u8, payload: &[u8]) -> io::Result<()> {
    out.write_all(&[status])?;
    out.write_all(&(payload.len() as u32).to_le_bytes())?;
    out.write_all(payload)?;
    out.flush()
}

/// Read one frame. A clean EOF at the very first byte is reported as
/// `ErrorKind::UnexpectedEof` with zero bytes read so a caller can tell "the peer
/// closed between frames" from "the peer closed inside a frame"; both are errors
/// here, and the distinction is only in the message.
pub fn read_frame<R: Read>(input: &mut R) -> io::Result<(u8, Vec<u8>)> {
    let mut status = [0u8; 1];
    input.read_exact(&mut status)?;
    let mut len = [0u8; 4];
    input.read_exact(&mut len)?;
    let length = u32::from_le_bytes(len);
    if length > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("frame length {length} exceeds the {MAX_FRAME}-byte limit"),
        ));
    }
    let mut payload = vec![0u8; length as usize];
    input.read_exact(&mut payload)?;
    Ok((status[0], payload))
}

/// Where the helper binary is. `BUSTY_ASM` names it explicitly; otherwise it is a
/// `busty-asm` sibling of the running `bustc`.
fn helper_program() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("BUSTY_ASM") {
        let path = PathBuf::from(path);
        return if path.is_file() {
            Ok(path)
        } else {
            Err(format!("{HOST}BUSTY_ASM names {}, which is not a file", path.display()))
        };
    }
    let exe = std::env::current_exe()
        .map_err(|e| format!("{HOST}could not find the running executable: {e}"))?;
    let sibling = exe.with_file_name("busty-asm");
    if sibling.is_file() {
        return Ok(sibling);
    }
    Err(format!(
        "{}no assembler helper found: `BUSTY_ASM` is unset and {} is not next to `{}`",
        HOST,
        sibling.display(),
        exe.display()
    ))
}

/// The prefix this crate's errors carry when the machine failed: a helper that
/// could not be found or started, or a pipe that broke under it.
const HOST: &str = crate::HOST_FAILURE_PREFIX;

/// One long-lived `busty-asm` child, reused for every module of a build.
pub struct HelperAssembler {
    program: PathBuf,
    triple: String,
    opt_level: u8,
    timeout: Duration,
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
    /// A helper that has already died once between modules is restarted no more:
    /// otherwise a crash loop would silently become a per-module spawn.
    restarted: bool,
}

impl HelperAssembler {
    /// Spawn the helper once. It is selected only when `BUSTY_ASM_HELPER` is set,
    /// so the default and the in-process arms are unchanged.
    pub fn start(triple: &str, opt_level: u8) -> Result<HelperAssembler, String> {
        let program = helper_program()?;
        let timeout = std::env::var("BUSTY_ASM_TIMEOUT_S")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .map(Duration::from_secs)
            .unwrap_or(DEFAULT_TIMEOUT);
        HelperAssembler::start_program(program, triple, opt_level, timeout)
    }

    /// Start against an explicit binary and deadline. The env-selected `start` is
    /// this; tests name the built helper and a short deadline directly.
    pub fn start_program(
        program: PathBuf,
        triple: &str,
        opt_level: u8,
        timeout: Duration,
    ) -> Result<HelperAssembler, String> {
        let (child, stdin, stdout) = spawn(&program, triple, opt_level)?;
        Ok(HelperAssembler {
            program,
            triple: triple.to_owned(),
            opt_level,
            timeout,
            child,
            stdin,
            stdout,
            restarted: false,
        })
    }

    /// Whether a build asked for the helper at all.
    pub fn requested() -> bool {
        std::env::var_os("BUSTY_ASM_HELPER").map(|v| !v.is_empty()).unwrap_or(false)
    }

    /// Whether the helper exited on its own between modules. `None` while it lives.
    fn death(&mut self) -> Option<String> {
        match self.child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) => Some(format!("{HOST}the assembler helper exited ({status}) between modules")),
            Err(e) => Some(format!("{HOST}could not check the assembler helper: {e}")),
        }
    }

    fn respawn(&mut self) -> Result<(), String> {
        let (child, stdin, stdout) = spawn(&self.program, &self.triple, self.opt_level)?;
        self.child = child;
        self.stdin = stdin;
        self.stdout = stdout;
        Ok(())
    }

    /// Assemble one module, or name the first thing that went wrong. Restarts a
    /// helper that died between modules exactly once; every other failure is loud.
    pub fn assemble(&mut self, module: &str) -> Result<Vec<u8>, String> {
        if let Some(reason) = self.death() {
            if self.restarted {
                return Err(format!("{reason}; it already restarted once, refusing to spawn per module"));
            }
            self.restarted = true;
            self.respawn()?;
        }

        write_frame(&mut self.stdin, 0, module.as_bytes())
            .map_err(|e| format!("{HOST}could not send a module to the assembler helper: {e}"))?;

        let reply = read_frame_with_deadline(&mut self.stdout, self.timeout);
        let (status, payload) = match reply {
            Ok(frame) => frame,
            Err(e) => {
                // A crash or hang mid-module leaves no trustworthy object; kill the
                // child so a later module cannot read a stale frame off a half-written
                // pipe.
                let _ = self.child.kill();
                return Err(format!("{HOST}the assembler helper failed while lowering a module: {e}"));
            }
        };

        match status {
            0 => Ok(payload),
            _ => Err(String::from_utf8_lossy(&payload).into_owned()),
        }
    }
}

impl Drop for HelperAssembler {
    fn drop(&mut self) {
        // Closing stdin is the helper's signal to exit; killing is the guarantee.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn(program: &PathBuf, triple: &str, opt_level: u8) -> Result<(Child, ChildStdin, ChildStdout), String> {
    let mut child = Command::new(program)
        .arg("--triple")
        .arg(triple)
        .arg("--opt-level")
        .arg(opt_level.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("{HOST}could not start the assembler helper {}: {e}", program.display()))?;
    let stdin = child.stdin.take().ok_or_else(|| "the assembler helper has no stdin".to_owned())?;
    let stdout = child.stdout.take().ok_or_else(|| "the assembler helper has no stdout".to_owned())?;
    Ok((child, stdin, stdout))
}

/// Read one frame, giving up after `timeout`. `poll` is what turns a hung helper
/// into a failed build instead of a hung one; a pipe has no `SO_RCVTIMEO`.
fn read_frame_with_deadline<R: Read + AsRawFd>(input: &mut R, timeout: Duration) -> io::Result<(u8, Vec<u8>)> {
    let deadline = Instant::now() + timeout;
    let fd = input.as_raw_fd();
    let mut header = [0u8; 5];
    read_exact_deadline(input, fd, &mut header, deadline)?;
    let length = u32::from_le_bytes([header[1], header[2], header[3], header[4]]);
    if length > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("frame length {length} exceeds the {MAX_FRAME}-byte limit"),
        ));
    }
    let mut payload = vec![0u8; length as usize];
    read_exact_deadline(input, fd, &mut payload, deadline)?;
    Ok((header[0], payload))
}

fn read_exact_deadline<R: Read>(input: &mut R, fd: i32, buf: &mut [u8], deadline: Instant) -> io::Result<()> {
    let mut filled = 0;
    while filled < buf.len() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the assembler helper did not reply in time"));
        }
        let millis = remaining.as_millis().min(i32::MAX as u128) as i32;
        let mut polled = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        // SAFETY: `poll` reads and writes `nfds` elements of the array it is given,
        // and this passes one stack `pollfd` with `nfds = 1`. `fd` came from
        // `input.as_raw_fd()` and `input` is exclusively borrowed for the whole call,
        // so the descriptor cannot be closed under it. `millis` is in `1..=i32::MAX`:
        // `remaining` is non-zero (checked above) and clamped to `i32::MAX`.
        let ready = unsafe { libc::poll(&mut polled, 1, millis) };
        match ready {
            0 => return Err(io::Error::new(io::ErrorKind::TimedOut, "the assembler helper did not reply in time")),
            n if n > 0 => {
                let read = input.read(&mut buf[filled..])?;
                if read == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "the assembler helper closed the pipe inside a frame",
                    ));
                }
                filled += read;
            }
            _ => {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }
        }
    }
    Ok(())
}

/// The helper's own args, so the binary and the parent agree on the flags.
pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<(String, u8), String> {
    let mut triple: Option<String> = None;
    let mut opt_level: u8 = 0;
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--triple" => triple = it.next(),
            "--opt-level" => {
                opt_level = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or_else(|| "--opt-level needs a number".to_owned())?;
            }
            other => return Err(format!("unexpected argument `{other}` (usage: busty-asm --triple TRIPLE --opt-level N)")),
        }
    }
    Ok((triple.ok_or_else(|| "--triple is required".to_owned())?, opt_level))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::os::unix::net::UnixStream;

    #[test]
    fn a_frame_round_trips() {
        let mut wire = Vec::new();
        write_frame(&mut wire, 1, b"hello").unwrap();
        let (status, payload) = read_frame(&mut Cursor::new(wire)).unwrap();
        assert_eq!(status, 1);
        assert_eq!(payload, b"hello");
    }

    #[test]
    fn an_oversize_length_is_refused_not_allocated() {
        let mut wire = Vec::new();
        wire.push(0u8);
        wire.extend_from_slice(&(MAX_FRAME + 1).to_le_bytes());
        let err = read_frame(&mut Cursor::new(wire)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn a_frame_cut_short_is_an_eof_never_a_partial_object() {
        // Status + length promising 8 bytes, but only 3 delivered.
        let mut wire = Vec::new();
        wire.push(0u8);
        wire.extend_from_slice(&8u32.to_le_bytes());
        wire.extend_from_slice(b"abc");
        let err = read_frame(&mut Cursor::new(wire)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn a_silent_helper_times_out_instead_of_hanging() {
        let (mut mine, _theirs) = UnixStream::pair().unwrap();
        let err = read_frame_with_deadline(&mut mine, Duration::from_millis(50)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn helper_args_parse_both_ways() {
        let (triple, level) = parse_args(["--triple".to_owned(), "x86_64-unknown-linux-gnu".to_owned(), "--opt-level".to_owned(), "2".to_owned()]).unwrap();
        assert_eq!(triple, "x86_64-unknown-linux-gnu");
        assert_eq!(level, 2);
        assert!(parse_args(["--triple".to_owned()]).is_err());
        assert!(parse_args(["--nonsense".to_owned()]).is_err());
    }
}
