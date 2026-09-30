//! 压缩包简易安装脚本生成工具 (Rust 复刻版)：读取压缩包与安装参数，生成 `Setup.ps1`。

mod analyze;
mod cli;
mod console;
mod errors;
mod glob;
mod normalize;
mod script;
mod sevenzip;
mod validate;

fn main() {
    console::init();
    let argv: Vec<String> =
        std::env::args_os().map(|arg| arg.to_string_lossy().into_owned()).collect();
    let code = match cli::dispatch(&argv) {
        Ok(()) => 0,
        Err(error) => {
            console::error(&error.to_string());
            error.exit_code()
        }
    };
    std::process::exit(code);
}
