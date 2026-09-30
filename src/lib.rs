//! 压缩包简易安装脚本生成工具 (Rust 复刻版) 的库入口。
//!
//! 各模块以库形式暴露：命令行入口 (`src/main.rs`) 与集成测试 (`tests/`) 共用同一套实现，
//! 解压程序解析这类逻辑不写第二遍。

pub mod analyze;
pub mod cli;
pub mod console;
pub mod errors;
pub mod glob;
pub mod normalize;
pub mod script;
pub mod sevenzip;
pub mod validate;
