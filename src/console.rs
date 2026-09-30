//! 控制台输出：Windows 下统一走 `WriteConsoleW`，避免中文在非 UTF-8 代码页的
//! 控制台里变成乱码；重定向到文件或管道时退回 UTF-8 字节流。

use std::borrow::Cow;
use std::io::Write;
use std::sync::OnceLock;

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;

    pub const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
    pub const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4;
    pub const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetStdHandle(n_std_handle: u32) -> *mut c_void;
        pub fn GetConsoleMode(handle: *mut c_void, mode: *mut u32) -> i32;
        pub fn SetConsoleMode(handle: *mut c_void, mode: u32) -> i32;
        pub fn WriteConsoleW(
            handle: *mut c_void,
            buffer: *const u16,
            length: u32,
            written: *mut u32,
            reserved: *mut c_void,
        ) -> i32;
    }
}

#[derive(Clone, Copy)]
enum Stream {
    Out,
    Err,
}

#[cfg(windows)]
#[derive(Clone, Copy)]
struct StreamState {
    handle: *mut std::ffi::c_void,
    is_console: bool,
    vt: bool,
}

#[cfg(windows)]
unsafe impl Send for StreamState {}
#[cfg(windows)]
unsafe impl Sync for StreamState {}

#[cfg(windows)]
struct State {
    out: StreamState,
    err: StreamState,
}

#[cfg(windows)]
static STATE: OnceLock<State> = OnceLock::new();

/// 初始化控制台：探测是否是真实控制台，并尽力打开 VT 序列支持。
pub fn init() {
    #[cfg(windows)]
    {
        let _ = STATE.set(unsafe { detect() });
    }
}

#[cfg(windows)]
unsafe fn detect() -> State {
    unsafe {
        State {
            out: probe(sys::GetStdHandle(sys::STD_OUTPUT_HANDLE)),
            err: probe(sys::GetStdHandle(sys::STD_ERROR_HANDLE)),
        }
    }
}

#[cfg(windows)]
unsafe fn probe(handle: *mut std::ffi::c_void) -> StreamState {
    unsafe {
        let mut mode: u32 = 0;
        if sys::GetConsoleMode(handle, &mut mode) == 0 {
            return StreamState { handle, is_console: false, vt: false };
        }
        let vt = sys::SetConsoleMode(handle, mode | sys::ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0;
        StreamState { handle, is_console: true, vt }
    }
}

#[cfg(windows)]
fn state(stream: Stream) -> StreamState {
    let state = STATE.get_or_init(|| unsafe { detect() });
    match stream {
        Stream::Out => state.out,
        Stream::Err => state.err,
    }
}

/// 输出一行 (自动补 CRLF)。
pub fn println(text: &str) {
    write(Stream::Out, &format!("{text}\r\n"));
}

/// 以红色输出一条错误信息。
pub fn error(text: &str) {
    write(Stream::Err, &format!("\u{1b}[31m{text}\u{1b}[0m\r\n"));
}

fn write(stream: Stream, text: &str) {
    let text = to_crlf(text);
    #[cfg(windows)]
    {
        let target = state(stream);
        if target.is_console {
            // 不支持 VT 的控制台剥掉 ANSI，免得落出转义序列
            let shown: Cow<'_, str> =
                if target.vt { Cow::Borrowed(&text) } else { strip_ansi(&text) };
            write_console(target.handle, &shown);
            return;
        }
    }
    // 重定向到文件或管道：退回 UTF-8 字节流，同样剥掉 ANSI (消费者多是日志或后续处理)
    let text = strip_ansi(&text);
    let bytes = text.as_bytes();
    let _ = match stream {
        Stream::Out => std::io::stdout().write_all(bytes),
        Stream::Err => std::io::stderr().write_all(bytes),
    };
    let _ = match stream {
        Stream::Out => std::io::stdout().flush(),
        Stream::Err => std::io::stderr().flush(),
    };
}

#[cfg(windows)]
fn write_console(handle: *mut std::ffi::c_void, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut start = 0usize;
    while start < wide.len() {
        let mut end = (start + 4096).min(wide.len());
        // 不要把代理对拆到两个分片里
        if end < wide.len() && (0xD800..0xDC00).contains(&wide[end - 1]) {
            end -= 1;
        }
        if end == start {
            end = (start + 4096).min(wide.len());
        }
        let mut written: u32 = 0;
        unsafe {
            sys::WriteConsoleW(
                handle,
                wide[start..].as_ptr(),
                (end - start) as u32,
                &mut written,
                std::ptr::null_mut(),
            );
        }
        start = end;
    }
}

/// 把单独的 LF 统一成 CRLF：Windows 控制台只写 LF 不会回到行首。
fn to_crlf(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut previous = '\0';
    for ch in text.chars() {
        if ch == '\n' && previous != '\r' {
            out.push('\r');
        }
        out.push(ch);
        previous = ch;
    }
    out
}

/// 去掉 ANSI 转义序列，供不支持 VT 的控制台与重定向输出使用。
fn strip_ansi(text: &str) -> Cow<'_, str> {
    if !text.contains('\u{1b}') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        out.push(ch);
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::{strip_ansi, to_crlf};

    #[test]
    fn lone_lf_becomes_crlf() {
        assert_eq!(to_crlf("a\nb"), "a\r\nb");
        assert_eq!(to_crlf("a\r\nb"), "a\r\nb");
    }

    #[test]
    fn ansi_is_stripped() {
        assert_eq!(strip_ansi("\u{1b}[31m错误\u{1b}[0m"), "错误");
        assert_eq!(strip_ansi("没有转义"), "没有转义");
    }
}
