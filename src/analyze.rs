//! 压缩包形态分析：调用 7za.exe 列出条目，判定解压后是否只生成一个文件夹。

use std::process::Command;

use crate::errors::Error;

/// 压缩包形态分析结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    /// 解压模式是否匹配到任何文件。
    pub matched: bool,
    /// 解压后是否只生成一个文件夹 (顶层不允许混有散文件)。
    pub is_single: bool,
    /// 那个唯一的顶层文件夹名；非单文件夹时为空串。
    pub top: String,
}

impl Shape {
    fn unmatched() -> Self {
        Shape { matched: false, is_single: false, top: String::new() }
    }
}

/// 用 7za.exe 分析压缩包。
///
/// 所谓"只有一个文件夹"，指解压出的所有条目都位于唯一的顶层文件夹下，且顶层不允许混有
/// 散文件。
pub fn analyze_zip(zip_file: &str, unzip_pattern: &str) -> Result<Shape, Error> {
    if unzip_pattern.is_empty() {
        return Ok(Shape::unmatched());
    }
    let output = Command::new("7za.exe")
        .args(["l", "-sccUTF-8", "-slt", "-ba", zip_file, &format!("-i!{unzip_pattern}")])
        .output();
    let output = match output {
        Ok(output) => output,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::MissingTool("未找到 7za.exe 这个外部程序. . .".to_string()));
        }
        Err(err) => {
            return Err(Error::User(format!("调用 7za.exe 失败！以下为错误详情：\n{err}")));
        }
    };
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(Error::User(format!("程序报错！以下为错误详情：\n{detail}")));
    }
    Ok(parse_listing(&String::from_utf8_lossy(&output.stdout)))
}

/// 解析 `7za l -sccUTF-8 -slt -ba` 的输出。
pub fn parse_listing(text: &str) -> Shape {
    let mut entries: Vec<(String, bool)> = Vec::new();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(path) = line.strip_prefix("Path = ") {
            entries.push((path.trim().to_string(), false));
        } else if let Some(attributes) = line.strip_prefix("Attributes = ") {
            if let Some(last) = entries.last_mut() {
                last.1 = attributes.contains('D');
            }
        }
    }
    if entries.is_empty() {
        return Shape::unmatched();
    }
    let mut tops: Vec<String> = Vec::new();
    let mut has_bare_file = false;
    for (path, is_dir) in &entries {
        let parts: Vec<&str> = path.split('\\').collect();
        let candidate = if parts.len() > 1 {
            Some(parts[0])
        } else if *is_dir {
            Some(path.as_str())
        } else {
            None
        };
        match candidate {
            Some(top) => {
                if !tops.iter().any(|item| item == top) {
                    tops.push(top.to_string());
                }
            }
            None => has_bare_file = true,
        }
    }
    let is_single = tops.len() == 1 && !has_bare_file;
    // 非单文件夹时脚本不会用到顶层文件夹名，这里留空以免把它内嵌进生成物
    let top = if is_single { tops.remove(0) } else { String::new() };
    Shape { matched: true, is_single, top }
}

#[cfg(test)]
mod tests {
    use super::parse_listing;

    const SINGLE: &str = "\
Path = MayeNano-5.5.1\r
Folder = +\r
Attributes = D\r
Path = MayeNano-5.5.1\\Maye Nano.exe\r
Attributes = A\r
";

    const NOTOP: &str = "\
Path = bin\r
Attributes = D\r
Path = bin\\opencc.exe\r
Attributes = A\r
Path = README.md\r
Attributes = A\r
";

    #[test]
    fn single_top_folder_is_detected() {
        let shape = parse_listing(SINGLE);
        assert!(shape.matched);
        assert!(shape.is_single);
        assert_eq!(shape.top, "MayeNano-5.5.1");
    }

    #[test]
    fn scattered_entries_are_not_single() {
        let shape = parse_listing(NOTOP);
        assert!(shape.matched);
        assert!(!shape.is_single);
        assert_eq!(shape.top, "");
    }

    #[test]
    fn bare_top_file_breaks_single() {
        let text = "Path = Top\\a.exe\nAttributes = A\nPath = loose.txt\nAttributes = A\n";
        let shape = parse_listing(text);
        assert!(!shape.is_single);
    }

    #[test]
    fn empty_listing_is_unmatched() {
        let shape = parse_listing("");
        assert!(!shape.matched);
    }
}
