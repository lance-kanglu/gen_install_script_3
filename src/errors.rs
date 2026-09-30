use std::fmt;

/// 统一错误类型；退出码与错误类别一一对应。
#[derive(Debug)]
pub enum Error {
    /// 用户输入或环境有问题，退出码 1。
    User(String),
    /// 缺少外部工具 (7za.exe)，退出码 2。
    MissingTool(String),
    /// 命令行用法错误，退出码 2。
    Usage(String),
}

impl Error {
    pub fn exit_code(&self) -> i32 {
        match self {
            Error::User(_) => 1,
            Error::MissingTool(_) => 2,
            Error::Usage(_) => 2,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::User(message) | Error::MissingTool(message) | Error::Usage(message) => {
                f.write_str(message)
            }
        }
    }
}

impl std::error::Error for Error {}
