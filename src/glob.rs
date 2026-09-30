//! 极简通配符匹配：只支持 `*` 与 `?`，用于 `--zip_file` 的 glob (Python 的 `glob.glob`
//! 在 Windows 上按名字大小写不敏感匹配，这里保持一致)。

use std::path::PathBuf;

/// 展开一个相对路径模式，返回按字典序排序的匹配结果。
///
/// 模式里的 `\` 与 `/` 都当作目录分隔符；`*` 与 `?` 是通配符；命中的路径必须真实存在。
pub fn glob(pattern: &str) -> Vec<String> {
    let components: Vec<String> = pattern
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    let mut results = Vec::new();
    walk(PathBuf::from("."), &components, &mut results);
    results.sort();
    results.dedup();
    results.into_iter().map(|path| path.to_string_lossy().into_owned()).collect()
}

fn walk(dir: PathBuf, components: &[String], results: &mut Vec<PathBuf>) {
    let Some((head, rest)) = components.split_first() else {
        if dir.exists() {
            results.push(dir);
        }
        return;
    };
    match head.as_str() {
        "." => walk(dir, rest, results),
        ".." => {
            if let Some(parent) = dir.parent() {
                walk(parent.to_path_buf(), rest, results);
            }
        }
        _ if has_wildcard(head) => {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                return;
            };
            let mut names: Vec<String> = entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            for name in names {
                if wildcard_match(head, &name) {
                    walk(dir.join(&name), rest, results);
                }
            }
        }
        _ => {
            let next = dir.join(head);
            if next.exists() {
                walk(next, rest, results);
            }
        }
    }
}

/// 模式里是否含通配符。
pub fn has_wildcard(text: &str) -> bool {
    text.contains('*') || text.contains('?')
}

/// 单段名字的通配符匹配：`*` 匹配任意长度，`?` 匹配单个字符，其余按字面量比较。
pub fn wildcard_match(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let (mut pi, mut ni) = (0usize, 0usize);
    let (mut star, mut mark) = (usize::MAX, 0usize);
    while ni < name.len() {
        if pi < pattern.len() && (pattern[pi] == '?' || pattern[pi].eq_ignore_ascii_case(&name[ni]))
        {
            pi += 1;
            ni += 1;
        } else if pi < pattern.len() && pattern[pi] == '*' {
            star = pi;
            mark = ni;
            pi += 1;
        } else if star != usize::MAX {
            pi = star + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < pattern.len() && pattern[pi] == '*' {
        pi += 1;
    }
    pi == pattern.len()
}

#[cfg(test)]
mod tests {
    use super::{has_wildcard, wildcard_match};

    #[test]
    fn wildcard_matching() {
        assert!(wildcard_match("*.exe", "a.exe"));
        assert!(wildcard_match("*.exe", ".exe"));
        assert!(!wildcard_match("*.exe", "a.exe.bak"));
        assert!(wildcard_match("a?c", "abc"));
        assert!(!wildcard_match("a?c", "ac"));
        assert!(wildcard_match("*", "任意名字"));
        assert!(wildcard_match("Maye *", "Maye Nano"));
        assert!(wildcard_match("A.EXE", "a.exe"), "Windows 下大小写不敏感");
        assert!(wildcard_match("a*b*c", "axxbyyc"));
        assert!(!wildcard_match("a*b*c", "axxbyy"));
    }

    #[test]
    fn wildcard_detection() {
        assert!(has_wildcard("*.7z"));
        assert!(has_wildcard("a?.7z"));
        assert!(!has_wildcard("a.7z"));
    }
}
