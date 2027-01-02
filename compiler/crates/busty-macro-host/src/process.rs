//! The process transport: one long-lived `busty-macro-host` child, one request per
//! line.
//!
//! The choice this file embodies is priced in `docs/proc-macro-hosting.md`. A host
//! process costs its own floor in memory that the compiler's budget does not see,
//! and buys isolation: a macro that aborts the process, or a dylib the loader
//! cannot open, ends the *child*, and the compiler reports a coded refusal naming
//! the macro and crate. In-process loading is cheaper and can kill the compiler,
//! so it is available for measurement and never the default.
//!
//! The pipe is not private to this protocol. A macro under expansion shares the
//! child's stdout and may print, with or without a newline; on stderr it may print
//! a great deal, and a pipe nobody drains fills and hangs the macro mid-write.
//!
//! An answer is framed twice, because a macro's output can land anywhere:
//!
//! - the host writes a record separator (RS, `\u{1e}`) immediately before the
//!   answer object, so a macro's half-written line cannot become part of the
//!   answer's own line — the answer is what follows the separator;
//! - every request carries a `seq` the answer echoes, so output that arrives after
//!   the separator is skipped rather than read as the next answer.
//!
//! Skipping is bounded twice — by the lines it skips and by the bytes one line
//! may buffer — because a writer that never ends a line never reaches the line
//! count: a macro that goes on printing either way is a coded refusal
//! (`host/flooded`, with the child killed) rather than a compiler that hangs. The
//! child's stderr goes to `/dev/null`, because a panic reaches the compiler
//! through the protocol, not through the macro's stderr.
//!
//! Every line of the protocol — a request and an answer alike — also carries
//! [`identity`], the release this build speaks. The two ends of the pipe are two
//! builds, and a `busty-macro-host` left behind by an older `bustc` is a different
//! release of the `proc_macro` bridge reaching into the same loader: both ends
//! compare the identifier before a dylib is opened, and a difference is a coded
//! refusal (`host/protocol-mismatch`) rather than an expansion answered across it.
//!
//! There is no per-expansion timeout, matching rustc: a macro that loops forever
//! hangs the compiler that invoked it.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::OnceLock;

use crate::{json, ErrorCode, MacroError, MacroKind};

/// One request line.
#[derive(Clone, Debug)]
pub struct Request {
    pub op: Op,
    pub dylib: PathBuf,
    pub kind: Option<MacroKind>,
    pub name: Option<String>,
    pub input: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    /// Load the crate and answer its declarations.
    List,
    /// Expand one derive over `input`.
    Derive,
}

impl Request {
    pub fn list(dylib: impl Into<PathBuf>) -> Request {
        Request { op: Op::List, dylib: dylib.into(), kind: None, name: None, input: None }
    }

    pub fn derive(dylib: impl Into<PathBuf>, name: impl Into<String>, input: impl Into<String>) -> Request {
        Request {
            op: Op::Derive,
            dylib: dylib.into(),
            kind: Some(MacroKind::Derive),
            name: Some(name.into()),
            input: Some(input.into()),
        }
    }

    /// The request as one line, tagged with the id the answer must echo and the
    /// release this build speaks.
    pub fn to_json(&self, seq: u64) -> String {
        let mut out = format!("{{\"seq\":{seq},\"protocol\":");
        out.push_str(&json::quote(identity()));
        out.push_str(",\"op\":");
        out.push_str(&json::quote(match self.op {
            Op::List => "list",
            Op::Derive => "derive",
        }));
        out.push_str(",\"dylib\":");
        out.push_str(&json::quote(&self.dylib.display().to_string()));
        if let Some(kind) = self.kind {
            out.push_str(",\"kind\":");
            out.push_str(&json::quote(kind.as_str()));
        }
        if let Some(name) = &self.name {
            out.push_str(",\"name\":");
            out.push_str(&json::quote(name));
        }
        if let Some(input) = &self.input {
            out.push_str(",\"input\":");
            out.push_str(&json::quote(input));
        }
        out.push('}');
        out
    }
}

/// One response line, decoded.
#[derive(Clone, Debug)]
pub struct Response {
    pub ok: bool,
    /// The release the host says it is, as it wrote [`identity`]. `None` when the
    /// answer carried none, which is a host from a build that predates the
    /// identifier.
    pub protocol: Option<String>,
    /// The crate the answer is about, resolved by the host from the dylib itself.
    pub crate_name: Option<String>,
    pub tokens: Option<String>,
    pub macros: Vec<(String, MacroKind)>,
    /// Helper attributes each derive registered, by macro name.
    pub macro_helpers: Vec<(String, Vec<String>)>,
    /// The host's own peak resident set, in kB, when it answered. A measurement of
    /// the host process, not of the compiler.
    pub peak_vm_hwm_kb: Option<u64>,
    pub vm_rss_kb: Option<u64>,
    pub load_vm_hwm_kb: Option<u64>,
    pub error: Option<MacroError>,
}

/// The byte the host writes immediately before every answer, so an answer is
/// findable inside a line a macro left half-written.
pub const RECORD_SEPARATOR: char = '\u{1e}';

/// The transport's own version. Bumped when the shape of a request or an answer
/// changes in a way a peer from the previous shape cannot read — a field is added
/// to, or removed from, the line, or an answer changes what it means. It is not the
/// crate version: a release may change without the protocol moving, and a protocol
/// change that an old host would misread is exactly what this number exists to
/// refuse.
pub const PROTOCOL_VERSION: u32 = 1;

/// The release identifier both ends of the pipe publish and compare:
/// `busty-macro-host <version> protocol <n> rustc <release>`.
///
/// Each end builds it from *its own* compilation — `CARGO_PKG_VERSION` of this
/// crate, [`PROTOCOL_VERSION`], and the compiler release this copy was built by
/// (`rustc_release`, written by `build.rs`). Inside one build the two ends link
/// the same copy of this crate and so name the same release; across two builds
/// they can only agree if all three values agree, which is the point. The rustc
/// release is in it because it names the `proc_macro` bridge the host will load a
/// dylib against: a host from another generation is the ABI mismatch that cannot
/// be seen after the load, only refused before it.
pub fn identity() -> &'static str {
    static IDENTITY: OnceLock<String> = OnceLock::new();
    IDENTITY.get_or_init(|| {
        format!(
            "busty-macro-host {} protocol {} rustc {}",
            env!("CARGO_PKG_VERSION"),
            PROTOCOL_VERSION,
            crate::rustc_release()
        )
    })
}

/// The clause both ends state in a mismatch refusal, so the contract reads the
/// same wherever it is refused: one release on both sides, and nothing crossed.
pub const ONE_RELEASE: &str =
    "the proc-macro bridge is one release on both sides, and a dylib is not loaded across the difference";

/// How many lines the client reads past before calling the host lost in its own
/// output. A macro that prints thousands of lines is tolerated; one that prints
/// without end is a refusal naming the host, not a compiler that hangs.
const MAX_SKIPPED_LINES: usize = 4096;

/// How many bytes of one line the client will buffer while it looks for an
/// answer. The line bound above only sees a line that ends: a macro that writes
/// one newline-free blob makes `read_line` grow its buffer until the compiler
/// dies, so the bytes are bounded as well. Generous — an answer is a token
/// stream of a few kilobytes — and finite.
const MAX_ANSWER_BYTES: usize = 8 * 1024 * 1024;

impl Response {
    /// The answer to request `seq`, or `None` when the line is not one: a macro's
    /// own `println!` is on the same pipe, and it is not a protocol message.
    ///
    /// The host prefixes its answer with [`RECORD_SEPARATOR`], so anything the
    /// macro wrote before it — including a line it never finished — is text before
    /// the separator and is not part of the answer.
    pub fn parse_for(line: &str, seq: u64) -> Option<Response> {
        let answer = match line.rsplit_once(RECORD_SEPARATOR) {
            Some((_, answer)) => answer,
            None => return None,
        };
        let fields = json::parse_object(answer)?;
        match json::field(&fields, "seq").and_then(|value| value.parse::<u64>().ok()) {
            Some(found) if found == seq => Response::parse(answer),
            _ => None,
        }
    }

    pub fn parse(line: &str) -> Option<Response> {
        let fields = json::parse_object(line)?;
        let ok = json::field(&fields, "ok") == Some("true");
        let number = |key: &str| json::field(&fields, key).and_then(|v| v.parse().ok());
        let mut macro_helpers = Vec::new();
        if let Some(list) = json::field(&fields, "macro_helpers") {
            for entry in list.split(';').filter(|e| !e.is_empty()) {
                if let Some((name, helpers)) = entry.split_once('=') {
                    macro_helpers.push((name.to_owned(), helpers.split(',').filter(|h| !h.is_empty()).map(str::to_owned).collect()));
                }
            }
        }
        let mut macros = Vec::new();
        if let Some(list) = json::field(&fields, "macros") {
            for entry in list.split(';').filter(|e| !e.is_empty()) {
                if let Some((kind, name)) = entry.split_once(':') {
                    if let Some(kind) = MacroKind::parse(kind) {
                        macros.push((name.to_owned(), kind));
                    }
                }
            }
        }
        let error = if ok {
            None
        } else {
            let code = json::field(&fields, "code").and_then(ErrorCode::parse).unwrap_or(ErrorCode::HostExited);
            Some(MacroError {
                code,
                message: json::field(&fields, "message").unwrap_or("the host refused without a reason").to_owned(),
                krate: json::field(&fields, "crate").map(str::to_owned),
                macro_name: json::field(&fields, "macro").map(str::to_owned),
            })
        };
        Some(Response {
            ok,
            protocol: json::field(&fields, "protocol").map(str::to_owned),
            crate_name: json::field(&fields, "crate").map(str::to_owned),
            tokens: json::field(&fields, "tokens").map(str::to_owned),
            macros,
            macro_helpers,
            peak_vm_hwm_kb: number("peak_vm_hwm_kb"),
            vm_rss_kb: number("vm_rss_kb"),
            load_vm_hwm_kb: number("load_vm_hwm_kb"),
            error,
        })
    }
}

/// A running host process and its pipe.
pub struct HostProcess {
    path: PathBuf,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    /// The id the next request carries; answers echo it.
    seq: u64,
}

impl HostProcess {
    /// Start `binary` and wait for its first read. The host is asked nothing until
    /// the first request, so this is the compiler telling the operating system it
    /// is about to need a second process, not the expansion itself.
    pub fn spawn(binary: &Path) -> Result<HostProcess, MacroError> {
        let mut child = Command::new(binary)
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Drained by nobody, a piped stderr fills and the macro blocks on its
            // next `eprintln!`; a macro's panic is carried by the protocol instead.
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| {
                // The host never ran, so nothing about the macro failed: this is
                // the loading side, and it reads `BUSTY002`, not `BUSTY004`.
                MacroError::new(
                    ErrorCode::Load,
                    format!("could not start the proc-macro host `{}`: {e}", binary.display()),
                )
            })?;
        let stdin = child.stdin.take().expect("a piped stdin");
        let stdout = BufReader::new(child.stdout.take().expect("a piped stdout"));
        Ok(HostProcess { path: binary.to_owned(), child, stdin, stdout, seq: 0 })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn request(&mut self, request: &Request) -> Result<Response, MacroError> {
        self.seq += 1;
        let seq = self.seq;
        let line = request.to_json(seq);
        if let Err(e) = writeln!(self.stdin, "{line}").and_then(|_| self.stdin.flush()) {
            return Err(self.died(format!("could not write to the host: {e}")));
        }
        let mut skipped = 0usize;
        let mut answer = String::new();
        loop {
            answer.clear();
            let read = self.stdout.by_ref().take(MAX_ANSWER_BYTES as u64).read_line(&mut answer);
            match read {
                Ok(0) => return Err(self.died("the host exited without answering".to_owned())),
                Ok(read) => {
                    if !answer.ends_with('\n') && read >= MAX_ANSWER_BYTES {
                        // The line ran past the byte cap without ending, so no answer
                        // can be found behind what the client already stopped
                        // buffering. The host is killed for the same reason the line
                        // bound kills it: an answer still queued would be read as the
                        // next request's.
                        let _ = self.child.kill();
                        let _ = self.child.wait();
                        return Err(MacroError::new(
                            ErrorCode::Flooded,
                            format!(
                                "a macro expanded by the proc-macro host `{}` wrote more than {MAX_ANSWER_BYTES} bytes \
                                 to the host's stdout without a newline or the host's answer to request {seq} among \
                                 them: the client stopped buffering and killed the host",
                                self.path.display()
                            ),
                        ));
                    }
                    if let Some(response) = Response::parse_for(answer.trim_end(), seq) {
                        // The host's own refusal first: a host that does not speak
                        // this release refuses the request before it opens anything,
                        // and its sentence names both sides. Only an answer that
                        // claims success is held to the identifier here, because that
                        // is the case where a stale host would otherwise answer as if
                        // it were this one.
                        if !response.ok {
                            return Ok(response);
                        }
                        let theirs = response.protocol.as_deref();
                        if theirs != Some(identity()) {
                            return Err(self.refuses(theirs));
                        }
                        return Ok(response);
                    }
                    skipped += 1;
                    if skipped > MAX_SKIPPED_LINES {
                        // The host is alive and still has an answer queued for this
                        // request; a later request would read that stale line as its
                        // own. So the child is killed here, and the refusal says what
                        // happened rather than reporting a death that did not occur.
                        let _ = self.child.kill();
                        let _ = self.child.wait();
                        return Err(MacroError::new(
                            ErrorCode::Flooded,
                            format!(
                                "a macro expanded by the proc-macro host `{}` wrote more than {MAX_SKIPPED_LINES} lines \
                                 to the host's stdout without the host's answer to request {seq} among them: \
                                 the client stopped reading and killed the host",
                                self.path.display()
                            ),
                        ));
                    }
                }
                Err(e) => return Err(self.died(format!("could not read from the host: {e}"))),
            }
        }
    }

    /// Expand one derive on the child and return its token text.
    pub fn expand_derive(
        &mut self,
        dylib: &Path,
        name: &str,
        input: &str,
    ) -> Result<String, MacroError> {
        let response = self.request(&Request::derive(dylib, name, input))?;
        match (response.ok, response.tokens) {
            (true, Some(tokens)) => Ok(tokens),
            (true, None) => Err(MacroError::new(ErrorCode::HostExited, "the host answered success with no tokens")),
            (false, _) => Err(response.error.unwrap_or_else(|| {
                MacroError::new(ErrorCode::HostExited, "the host answered failure with no code")
            })),
        }
    }

    /// The refusal for an answer from a host that is not this release. The code is
    /// the loading side's, like a missing host binary: nothing about the macro
    /// failed, the compiler does not have a host it can hand this dylib to.
    fn refuses(&mut self, theirs: Option<&str>) -> MacroError {
        // The pipe is abandoned rather than drained: the host is a build the
        // compiler will not take an answer from, and the next request must not read
        // one. Dropping the struct kills it either way; killing it here says why.
        let _ = self.child.kill();
        let _ = self.child.wait();
        let ours = identity();
        let message = match theirs {
            Some(theirs) => format!(
                "the proc-macro host `{}` speaks `{theirs}` and this compiler speaks `{ours}`: {ONE_RELEASE}",
                self.path.display()
            ),
            None => format!(
                "the proc-macro host `{}` answered without a release identifier and this compiler speaks `{ours}`: \
                 {ONE_RELEASE}",
                self.path.display()
            ),
        };
        MacroError::new(ErrorCode::ProtocolMismatch, message)
    }

    fn died(&mut self, reason: String) -> MacroError {
        let status = self.child.try_wait().ok().flatten();
        let code = match status {
            Some(status) => match status.code() {
                Some(code) => format!("exit status {code}"),
                None => "a signal".to_owned(),
            },
            None => "no status yet".to_owned(),
        };
        MacroError::new(
            ErrorCode::HostExited,
            format!(
                "the proc-macro host `{}` died while answering ({reason}; {code})",
                self.path.display()
            ),
        )
    }
}

impl Drop for HostProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_round_trips_through_the_line_protocol() {
        let request = Request::derive("/tmp/libhello_derive.so", "Greeting", "struct Greeter;");
        let fields = json::parse_object(&request.to_json(7)).expect("a flat object");
        assert_eq!(json::field(&fields, "seq"), Some("7"));
        assert_eq!(json::field(&fields, "op"), Some("derive"));
        assert_eq!(json::field(&fields, "dylib"), Some("/tmp/libhello_derive.so"));
        assert_eq!(json::field(&fields, "kind"), Some("derive"));
        assert_eq!(json::field(&fields, "name"), Some("Greeting"));
        assert_eq!(json::field(&fields, "input"), Some("struct Greeter;"));
    }

    #[test]
    fn a_line_without_the_requests_seq_is_not_its_answer() {
        let answer = format!("{RECORD_SEPARATOR}{{\"seq\":12,\"ok\":true,\"tokens\":\"fn main () {{ }}\"}}");
        assert!(Response::parse_for(&answer, 12).is_some(), "the answer to request 12 was not recognised");
        assert!(Response::parse_for(&answer, 11).is_none(), "an answer to another request was accepted");
        assert!(Response::parse_for("chatty says hi", 12).is_none(), "a macro's own println! was read as an answer");
        assert!(Response::parse_for("{\"ok\":true}", 12).is_none(), "an untagged object was read as an answer");
    }

    #[test]
    fn a_half_written_macro_line_does_not_eat_the_answer() {
        // The repro that deadlocked: the macro flushed "chatty says hi" with no
        // newline, the host's answer landed on the same line, and the client saw
        // one unrecognisable line and then waited for another that never came.
        let glued = format!(
            "chatty says hi{RECORD_SEPARATOR}{{\"seq\":3,\"ok\":true,\"tokens\":\"fn main () {{ }}\"}}"
        );
        let answer = Response::parse_for(&glued, 3).expect("the answer after the separator is the answer");
        assert_eq!(answer.tokens.as_deref(), Some("fn main () { }"));
        // A macro's own object is still not an answer: it carries no separator,
        // and its seq would have to be forged on top of that.
        assert!(Response::parse_for("{\"seq\":3,\"ok\":true}", 3).is_none());
    }

    #[test]
    fn a_success_response_carries_tokens_and_readings() {
        let line = "{\"ok\":true,\"tokens\":\"fn main () { }\",\"peak_vm_hwm_kb\":4100,\"load_vm_hwm_kb\":3900}";
        let response = Response::parse(line).expect("parses");
        assert!(response.ok);
        assert_eq!(response.tokens.as_deref(), Some("fn main () { }"));
        assert_eq!(response.peak_vm_hwm_kb, Some(4100));
        assert_eq!(response.load_vm_hwm_kb, Some(3900));
        assert_eq!(response.vm_rss_kb, None);
        assert!(response.error.is_none());
    }

    #[test]
    fn a_refusal_response_carries_its_code_and_names() {
        let line = "{\"ok\":false,\"code\":\"host/macro-panicked\",\"message\":\"panicked: boom\",\"crate\":\"hello_derive\",\"macro\":\"Panicky\"}";
        let response = Response::parse(line).expect("parses");
        assert!(!response.ok);
        let error = response.error.expect("an error");
        assert_eq!(error.code, ErrorCode::Panicked);
        assert_eq!(error.krate.as_deref(), Some("hello_derive"));
        assert_eq!(error.macro_name.as_deref(), Some("Panicky"));
        assert_eq!(error.message, "panicked: boom");
    }
}
