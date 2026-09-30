//! 参数值的禁字符表；这是禁字符判定的唯一事实来源。
//!
//! 参考项目生成的是 `Setup.cmd`，它开启了 `SETLOCAL ENABLEDELAYEDEXPANSION` 并把变量
//! 展开进未加引号的位置，所以 `!`、`&`、`|`、`^`、`<`、`>`、`(`、`)` 一律不能出现。
//! 本项目生成的是 `Setup.ps1`：每个参数值都写成 PowerShell 单引号字符串字面量 (其中的
//! `'` 会转义成 `''`)，上面那批 CMD 特殊字符在单引号里都是普通字符，因此**不再拦截**。
//!
//! 保留下来的只有真正会破坏 .ps1 的字符：cmd 会先于本程序展开的 `%`、会干扰向解压程序
//! 传参时引号配对的 `"`，以及会打断脚本行结构的 CR/LF。通配符 `*` 与 `?` 只在
//! `--zip_file` 与 `--unzip_pattern` 里有意义，其余参数里它们是非法文件名字符，同样拒绝。

use crate::errors::Error;

/// 一个禁字符及其说明；`display` 用于报错展示 (控制字符写成转义形式)。
pub struct Forbidden {
    pub ch: char,
    pub display: &'static str,
    pub hint: &'static str,
}

/// 任何参数值都不允许的字符；顺序即报错渲染顺序，也是命中多个字符时的优先级。
pub const FORBIDDEN: &[Forbidden] = &[
    Forbidden {
        ch: '%',
        display: "%",
        hint: "在 cmd 里会先于本程序被展开，请用 : 代替 % 防止展开",
    },
    Forbidden {
        ch: '"',
        display: "\"",
        hint: "会干扰向解压程序传参时的引号配对，Windows 文件名本身也不允许它",
    },
    Forbidden {
        ch: '\r', display: "\\r", hint: "回车会打断脚本的行结构，无法写进单引号字面量"
    },
    Forbidden {
        ch: '\n', display: "\\n", hint: "换行会打断脚本的行结构，无法写进单引号字面量"
    },
];

/// 通配符字符；仅 `--zip_file` 与 `--unzip_pattern` 允许，其余参数里是非法文件名字符。
pub const WILDCARDS: &[Forbidden] = &[
    Forbidden {
        ch: '*', display: "*", hint: "是通配符，只能用于 --zip_file 与 --unzip_pattern"
    },
    Forbidden {
        ch: '?', display: "?", hint: "是通配符，只能用于 --zip_file 与 --unzip_pattern"
    },
];

/// 校验一个命令行参数值；命中禁字符即报错。
///
/// `allow_wildcards` 供 `--zip_file` 与 `--unzip_pattern` 放行通配符。必须在 `:` → `%` 的
/// 替换之前调用：`:` 是转义占位符，替换后才会变成 `%`。
pub fn check_forbidden(name: &str, value: &str, allow_wildcards: bool) -> Result<(), Error> {
    if value.is_empty() {
        return Ok(());
    }
    let mut found: Vec<&Forbidden> =
        FORBIDDEN.iter().filter(|item| value.contains(item.ch)).collect();
    if !allow_wildcards {
        found.extend(WILDCARDS.iter().filter(|item| value.contains(item.ch)));
    }
    if let Some(item) = found.first() {
        return Err(Error::User(format!(
            "指定的 {name} 有误，不能直接含有 {} 原因：{}",
            item.display, item.hint
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{FORBIDDEN, check_forbidden};

    #[test]
    fn cmd_special_chars_are_allowed_now() {
        // 这正是改用 .ps1 的理由：这批字符在单引号字面量里都是普通字符
        for value in ["MAME Plus!", "A&B", "A(B)", "C|D", "E^F", "G<H", "I>J", "O'Brien", "P$Q"] {
            assert!(check_forbidden("--program_folder", value, false).is_ok(), "{value}");
        }
    }

    #[test]
    fn wildcards_pass_only_in_wildcard_params() {
        assert!(check_forbidden("--zip_file", ".\\*.7z", true).is_ok());
        assert!(check_forbidden("--unzip_pattern", "a?.exe", true).is_ok());
        assert!(check_forbidden("--zip_file", ".\\*.7z.001", true).is_ok());
    }

    #[test]
    fn wildcards_are_rejected_elsewhere() {
        for value in ["*", "?", "a*b", "a?b"] {
            let error = check_forbidden("--program_folder", value, false).unwrap_err().to_string();
            assert!(error.contains("是通配符，只能用于 --zip_file 与 --unzip_pattern"), "{error}");
        }
    }

    #[test]
    fn percent_and_quote_are_rejected() {
        let error =
            check_forbidden("--program_folder", "%LocalAppData%", false).unwrap_err().to_string();
        assert!(error.contains("请用 : 代替 %"), "{error}");
        let error = check_forbidden("--program_folder", "a\"b", false).unwrap_err().to_string();
        assert!(error.contains("引号配对"), "{error}");
    }

    #[test]
    fn control_chars_are_reported_as_escapes() {
        let error = check_forbidden("--path_sub_dir", "a\rb", false).unwrap_err().to_string();
        assert!(error.contains("不能直接含有 \\r"), "{error}");
        assert!(FORBIDDEN.iter().any(|item| item.ch == '\n'));
    }

    #[test]
    fn ordinary_characters_pass() {
        assert!(check_forbidden("--program_folder", "中文 名字 #1", false).is_ok());
    }
}
