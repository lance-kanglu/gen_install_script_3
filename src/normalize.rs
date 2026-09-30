//! 参数清洗：分隔符统一、把 `:` 还原为 `%`、把 `#` 还原为 `*`、剥除结尾斜杠与首尾空白。

use crate::errors::Error;
use crate::validate::check_forbidden;

/// 规范化一个路径类参数。
///
/// 顺序固定，每一步都会影响后面：禁字符检查必须排在 `:` / `#` 替换之前 (`:` 与 `#` 是
/// 占位符，替换后才会变成 `%` 与 `*`)。
pub fn normalize_param(
    name: &str,
    value: &str,
    old_separator: char,
    new_separator: char,
) -> Result<String, Error> {
    if value.is_empty() {
        return Ok(String::new());
    }
    check_forbidden(name, value)?;
    if is_absolute_path(value) {
        return Err(Error::User(format!(
            "指定的 {name} 有误，不能是绝对路径！请输入相对路径；注意 : 会还原为 %，不能用于盘符"
        )));
    }
    let mut text = value.replace(old_separator, &new_separator.to_string());
    text = text.replace(':', "%");
    text = text.replace('#', "*");
    let text = text.trim_end_matches(['\\', '/']);
    Ok(text.trim().to_string())
}

/// 判断是否是盘符或 UNC 形式的绝对路径。
fn is_absolute_path(value: &str) -> bool {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() >= 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':' {
        return chars.len() == 2 || chars[2] == '\\' || chars[2] == '/';
    }
    value.starts_with("\\\\")
}

/// 去掉路径最前面的 `folder` 前缀。
///
/// 仅当路径以 `folder\` 开头时去掉 `folder\`；当路径就是 `folder` 本身时返回空串；
/// 其余情况原样返回。这样 `MyApp\MyApp\a.exe` 只剥掉第一层。
pub fn strip_folder_prefix(path: &str, folder: &str) -> String {
    let prefix = format!("{folder}\\");
    if let Some(rest) = path.strip_prefix(&prefix) {
        return rest.to_string();
    }
    if path == folder {
        return String::new();
    }
    path.to_string()
}

#[cfg(test)]
mod tests {
    use super::{is_absolute_path, normalize_param, strip_folder_prefix};

    #[test]
    fn placeholders_are_restored() {
        assert_eq!(
            normalize_param("--ipd", ":LocalAppData:\\Props", '/', '\\').unwrap(),
            "%LocalAppData%\\Props"
        );
        assert_eq!(normalize_param("--uzp", "#.exe", '\\', '/').unwrap(), "*.exe");
        assert_eq!(normalize_param("--zf", "./Setup-#.7z", '/', '\\').unwrap(), ".\\Setup-*.7z");
    }

    #[test]
    fn separators_and_trailing_slashes_are_normalized() {
        assert_eq!(normalize_param("--psd", "A/B/C/", '/', '\\').unwrap(), "A\\B\\C");
        assert_eq!(normalize_param("--uzp", "A\\B\\", '\\', '/').unwrap(), "A/B");
    }

    #[test]
    fn empty_value_stays_empty() {
        assert_eq!(normalize_param("--psd", "", '/', '\\').unwrap(), "");
    }

    #[test]
    fn cmd_special_characters_survive_normalization() {
        assert_eq!(normalize_param("--pf", "MAME Plus!", '/', '\\').unwrap(), "MAME Plus!");
        assert_eq!(normalize_param("--pf", "A (x) & B", '/', '\\').unwrap(), "A (x) & B");
    }

    #[test]
    fn percent_and_wildcards_are_rejected() {
        assert!(normalize_param("--zf", ".\\*.7z", '/', '\\').is_err());
        assert!(normalize_param("--pf", "%LocalAppData%", '/', '\\').is_err());
        assert!(normalize_param("--zf", ".\\a?.7z", '/', '\\').is_err());
    }

    #[test]
    fn absolute_paths_are_rejected() {
        for value in ["C:\\a.7z", "C:", "C:/a.7z", "\\\\server\\share\\x.7z"] {
            assert!(is_absolute_path(value), "{value}");
            assert!(normalize_param("--zf", value, '/', '\\').is_err(), "{value}");
        }
        assert!(!is_absolute_path(".\\a.7z"));
        assert!(!is_absolute_path("C:foo"));
    }

    #[test]
    fn folder_prefix_is_stripped_once() {
        assert_eq!(strip_folder_prefix("MyApp\\MyApp\\a.exe", "MyApp"), "MyApp\\a.exe");
        assert_eq!(strip_folder_prefix("MyApp\\a.exe", "MyApp"), "a.exe");
        assert_eq!(strip_folder_prefix("MyApp", "MyApp"), "");
        assert_eq!(strip_folder_prefix("Other\\a.exe", "MyApp"), "Other\\a.exe");
    }
}
