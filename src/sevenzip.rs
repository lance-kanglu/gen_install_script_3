//! 解压程序解析：优先用 `Path` 里的 `7za.exe`，其次从注册表安装信息解析完整版 7-Zip 的
//! `7z.exe`。
//!
//! 完整版 7-Zip 默认不把安装目录加入 `Path`，但安装时会在注册表里留下安装信息：机器级
//! 安装写 `HKLM\SOFTWARE\7-Zip`，用户级安装写 `HKCU\Software\7-Zip`，值 `Path` 指向安装
//! 目录，`7z.exe` 就在其中。这里用 `reg.exe` 查询 (Windows 自带，免去引入注册表依赖)；
//! `/reg:64` 与 `/reg:32` 两个视角覆盖 WOW64 重定向，32 位与 64 位安装都能找到。

use std::path::Path;
use std::process::{Command, Stdio};

use crate::errors::Error;

/// 依次尝试的注册表位置；顺序即优先级，`Path` 值解析出的 `7z.exe` 必须真实存在才算命中。
const REGISTRY_SLOTS: &[(&str, &str)] = &[
    (r"HKCU\Software\7-Zip", ""),
    (r"HKLM\SOFTWARE\7-Zip", "/reg:64"),
    (r"HKLM\SOFTWARE\7-Zip", "/reg:32"),
];

/// 解析可用的解压程序：`Path` 里的 `7za.exe` 优先，注册表里完整版 7-Zip 的 `7z.exe` 次之。
pub fn resolve() -> Result<String, Error> {
    // 只要能拉起就算可用：探测 `i` (列出支持的格式) 是否能执行，不关心其退出码
    let probe =
        Command::new("7za.exe").arg("i").stdout(Stdio::null()).stderr(Stdio::null()).status();
    if probe.is_ok() {
        return Ok("7za.exe".to_string());
    }
    if let Some(exe) = registry_7z_exe() {
        return Ok(exe);
    }
    Err(Error::MissingTool(
        "未找到 7za.exe 这个外部程序，注册表里也没有完整版 7-Zip 的 7z.exe. . .".to_string(),
    ))
}

/// 从注册表安装信息解析完整版 7-Zip 的 `7z.exe`；解析不到或文件不存在则返回 `None`。
pub fn registry_7z_exe() -> Option<String> {
    for (key, view) in REGISTRY_SLOTS {
        let mut command = Command::new("reg.exe");
        command.args(["query", key, "/v", "Path"]);
        if !view.is_empty() {
            command.arg(view);
        }
        let Ok(output) = command.stdout(Stdio::piped()).stderr(Stdio::null()).output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let Some(dir) = parse_reg_sz(&String::from_utf8_lossy(&output.stdout), "Path") else {
            continue;
        };
        let exe = format!("{}\\7z.exe", dir.trim_end_matches('\\'));
        if Path::new(&exe).is_file() {
            return Some(exe);
        }
    }
    None
}

/// 从 `reg query /v <name>` 的输出里取出 `REG_SZ` 值；值本身可以含空格。
///
/// 名字须完整匹配 (后面跟空白)，以免把 `Path64` 误认成 `Path`。
pub fn parse_reg_sz(text: &str, name: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(name) else { continue };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let Some(index) = rest.find("REG_SZ") else { continue };
        let value = rest[index + "REG_SZ".len()..].trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::parse_reg_sz;

    #[test]
    fn reg_sz_value_with_spaces_is_parsed() {
        let text = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\7-Zip\r\n    Path    REG_SZ    C:\\Program Files\\7-Zip\\\r\n";
        assert_eq!(parse_reg_sz(text, "Path").as_deref(), Some("C:\\Program Files\\7-Zip\\"));
    }

    #[test]
    fn path64_is_not_mistaken_for_path() {
        let text = "    Path64    REG_SZ    C:\\Program Files\\7-Zip\\\r\n";
        assert_eq!(parse_reg_sz(text, "Path"), None);
    }

    #[test]
    fn missing_or_empty_value_returns_none() {
        assert_eq!(parse_reg_sz("", "Path"), None);
        assert_eq!(parse_reg_sz("    Path    REG_SZ    \r\n", "Path"), None);
        assert_eq!(parse_reg_sz("    LargePages    REG_DWORD    0x1\r\n", "Path"), None);
    }
}
