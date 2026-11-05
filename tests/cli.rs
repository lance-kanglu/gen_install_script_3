//! 端到端测试：真的调用编译产物生成 `Setup.ps1`，并与 `tests/golden` 下的参照逐字节比对。
//!
//! 生成参照需要解压程序 (Path 里的 `7za.exe`，或注册表里完整版 7-Zip 的 `7z.exe`)；缺失时
//! 相关用例跳过 (打印一行提示)，其余用例照常运行。参照有预期变更时用
//! `UPDATE_GOLDEN=1 cargo test` 重写。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use gen_install_script_3::{script, sevenzip};

/// 编译产物的绝对路径，由 Cargo 注入。
fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_Gen-InstallScript3")
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// 测试侧的解压程序解析直接用产品代码 (`src/sevenzip.rs`)，不写第二遍。
fn find_tool() -> Option<String> {
    sevenzip::resolve().ok()
}

fn has_tool() -> bool {
    find_tool().is_some()
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let path =
            std::env::temp_dir().join(format!("gis3-test-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path).expect("创建临时目录失败");
        TempDir { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// 造一个固定内容的压缩包：顶层只有一个文件夹 `TestApp`。
fn build_archive(dir: &Path) -> PathBuf {
    build_archive_with_top(dir, "TestApp", "TestApp.7z")
}

fn run(args: &[&str], cwd: &Path) -> std::process::Output {
    Command::new(exe()).args(args).current_dir(cwd).output().expect("无法启动生成程序")
}

/// 造一个顶层文件夹名可定制的压缩包，用来模拟「软件更新后包内顶层文件夹名跟着版本号变」。
fn build_archive_with_top(dir: &Path, top: &str, archive_name: &str) -> PathBuf {
    let tool = find_tool().expect("测试需要 7za.exe，或装有完整版 7-Zip");
    let source = dir.join(format!("src-{top}"));
    std::fs::create_dir_all(source.join(top).join("sub")).unwrap();
    std::fs::write(source.join(top).join("a.exe"), b"x").unwrap();
    std::fs::write(source.join(top).join("sub").join("b.txt"), b"y").unwrap();
    let archive = dir.join(archive_name);
    let status = Command::new(&tool)
        .args(["a", "-t7z"])
        .arg(&archive)
        .arg(top)
        .current_dir(&source)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("调用解压程序失败");
    assert!(status.success(), "打包测试压缩包失败");
    archive
}

fn check_golden(name: &str, actual: &[u8]) {
    let path = manifest_dir().join("tests").join("golden").join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        eprintln!("已更新参照 {}", path.display());
        return;
    }
    let expected = std::fs::read(&path).unwrap_or_else(|_| {
        panic!("缺少参照 {}，可运行 UPDATE_GOLDEN=1 cargo test 生成", path.display())
    });
    if expected != actual {
        let expected = String::from_utf8_lossy(&expected);
        let actual_text = String::from_utf8_lossy(actual);
        let diff: Vec<String> = expected
            .lines()
            .zip(actual_text.lines())
            .enumerate()
            .filter(|(_, (left, right))| left != right)
            .map(|(index, (left, right))| {
                format!("第 {} 行\n  参照：{left}\n  实际：{right}", index + 1)
            })
            .collect();
        panic!(
            "{name} 与生成结果不一致：\n{}\n(参照 {} 行，实际 {} 行)",
            diff.join("\n"),
            expected.lines().count(),
            actual_text.lines().count()
        );
    }
}

#[test]
fn version_is_printed() {
    let output = run(&["--version"], &manifest_dir());
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    // 版本号由 Cargo.toml 派生，断言不再另写一份常量
    let expected = format!("压缩包简易安装脚本生成工具 {}", script::version());
    assert!(text.contains(&expected), "{text}");
}

#[test]
fn no_arguments_prints_help_and_exits_zero() {
    let output = run(&[], &manifest_dir());
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("用法："), "{text}");
    assert!(text.contains("programs-notop"), "{text}");
}

#[test]
fn unknown_command_exits_two() {
    let output = run(&["nope"], &manifest_dir());
    assert_eq!(output.status.code(), Some(2));
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("没有 nope 这个子命令"), "{text}");
}

#[test]
fn forbidden_character_exits_one() {
    // 通配符只允许 --zip_file / --unzip_pattern；-pf 里的 * 与 ? 照旧拒绝
    let output =
        run(&["programs", "-zf", ".\\TestApp.7z", "-uzp", "*", "-pf", "a*b"], &manifest_dir());
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("是通配符，只能用于 --zip_file 与 --unzip_pattern"), "{text}");
}

#[test]
fn cmd_special_characters_are_now_accepted() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("special");
    build_archive(&dir.path);
    let output = run(
        &["programs", "-zf", ".\\TestApp.7z", "-uzp", "*", "-pf", "MAME Plus! (x) & y $ 'z #"],
        &dir.path,
    );
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let script = std::fs::read_to_string(dir.join("Setup.ps1")).unwrap();
    // 值原样保留 (含字面量 #)，只有单引号被转义
    assert!(script.contains("$ShortcutName"), "生成脚本结构异常");
    assert!(
        script.contains(r"$RenamedDir = 'MAME Plus! (x) & y $ ''z #'"),
        "特殊字符没有被正确转义"
    );
    assert!(!script.contains('（'), "生成脚本里不允许出现全角圆括号");
    assert!(!script.contains("#Requires"), "不再写 #Requires 守卫");
    // 文件带 UTF-8 BOM，这里先剥掉再看首行
    assert!(script.trim_start_matches('\u{feff}').starts_with("# 本脚本由 "), "第一行应是头部注释");
}

/// 通配符直接用 * 输入：-zf 带 * 也能匹配到压缩包，生成的脚本原样内嵌。
#[test]
fn wildcard_zip_file_is_matched_directly() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("wildcard");
    build_archive(&dir.path);
    let output =
        run(&["programs", "-zf", ".\\Test*.7z", "-uzp", "*", "-pf", "Test App"], &dir.path);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let script = std::fs::read_to_string(dir.join("Setup.ps1")).unwrap();
    assert!(script.contains(r"$ZipFile = '.\Test*.7z'"), "通配符应原样内嵌：\n{script}");
    assert!(script.contains(r"$UnzipPattern = '*'"), "通配符应原样内嵌：\n{script}");
}

/// 通配符同时匹配到多个压缩包时生成期直接报错，绝不静默挑一个。
#[test]
fn multiple_zip_matches_are_rejected() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("multi-zip");
    build_archive(&dir.path);
    std::fs::copy(dir.join("TestApp.7z"), dir.join("TestB.7z")).unwrap();
    let output =
        run(&["programs", "-zf", ".\\Test*.7z", "-uzp", "*", "-pf", "Test App"], &dir.path);
    assert_eq!(output.status.code(), Some(1), "{}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("同时匹配到多个文件"), "{text}");
    assert!(!dir.join("Setup.ps1").exists(), "校验失败时不应写出产物");
}

/// 安装期与生成期同一规则：目录里多出一个同匹配的文件就中止，绝不换装别的压缩包。
#[test]
fn install_fails_when_wildcard_becomes_ambiguous() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("install-ambig");
    build_archive(&dir.path);
    let install_dir = std::env::temp_dir().join(format!("gis3-ambig-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&install_dir);
    let ipd = format!(":TEMP:\\{}", install_dir.file_name().unwrap().to_string_lossy());
    let output = run(
        &[
            "raw-config",
            "-zf",
            ".\\Test*.7z",
            "-uzp",
            "*",
            "-ipd",
            &ipd,
            "-rd",
            "Test App",
            "-sc",
            "1",
        ],
        &dir.path,
    );
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    std::fs::copy(dir.join("TestApp.7z"), dir.join("TestB.7z")).unwrap();
    let (stdout, code) = launch_installer(&dir, "");
    assert_eq!(code, Some(1), "多匹配应中止安装：\n{stdout}");
    assert!(stdout.contains("同时匹配到多个文件"), "{stdout}");
    assert!(!install_dir.exists(), "中止前不应动安装目录");
}

/// 安装包放在带方括号的目录里 (整条路径的 [ ] 都是普通字符) 时，通配符也要能找到压缩包：
/// PowerShell 的 -Path 会把 [ ] 当成字符集，脚本必须按字面量进入目录，再用 -Filter 匹配文件名。
#[test]
fn wildcard_zip_in_bracket_directories_installs() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let root = TempDir::new("bracket");
    // 生成器与安装脚本都在带方括号的目录里工作，与真实资源目录 (如「[03] 兴趣」) 一致
    let dir = root.path.join("[03] 兴趣").join("[远程与串流]");
    std::fs::create_dir_all(&dir).unwrap();
    build_archive(&dir);
    std::fs::rename(dir.join("TestApp.7z"), dir.join("TestApp-5.5.1.7z")).unwrap();

    let install_dir = std::env::temp_dir().join(format!("gis3-bracket-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&install_dir);
    let ipd = format!(":TEMP:\\{}", install_dir.file_name().unwrap().to_string_lossy());
    let output = run(
        &[
            "raw-config",
            "-zf",
            ".\\TestApp-*.7z",
            "-uzp",
            "*",
            "-ipd",
            &ipd,
            "-rd",
            "Test App",
            "-sc",
            "1",
        ],
        &dir,
    );
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));

    let answer = dir.join("answer.txt");
    std::fs::write(&answer, "").unwrap();
    let result = launcher_command(&dir.join("Setup.cmd"))
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::from(std::fs::File::open(&answer).unwrap()))
        .output()
        .expect("无法启动 cmd.exe");
    let stdout = String::from_utf8_lossy(&result.stdout);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.code(), Some(0), "带方括号的目录下安装失败：\n{stdout}\n{stderr}");
    assert!(stdout.contains("压缩档案："), "脚本没有走到解压就中止了：\n{stdout}");
    assert!(install_dir.join("Test App").join("a.exe").is_file(), "带方括号的目录下没有解压出文件");
    let _ = std::fs::remove_dir_all(&install_dir);
}

/// 换新版本的包时不必重新生成脚本：顶层文件夹名在安装时从压缩包条目现场推导，
/// 所以顶层文件夹从 TestApp 变成 TestApp-2.0 后，重命名照样落到 -rd 指定的目录上。
#[test]
fn new_archive_with_other_top_folder_needs_no_regeneration() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("version-swap");
    build_archive(&dir.path);
    let install_dir = std::env::temp_dir().join(format!("gis3-swap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&install_dir);
    let ipd = format!(":TEMP:\\{}", install_dir.file_name().unwrap().to_string_lossy());
    let output = run(
        &[
            "raw-config",
            "-zf",
            ".\\TestApp*.7z",
            "-uzp",
            "*",
            "-ipd",
            &ipd,
            "-rd",
            "Test App",
            "-sc",
            "1",
        ],
        &dir.path,
    );
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));

    // 只换压缩包 (模拟软件更新)：删掉旧包，放入顶层文件夹名不同的新包，脚本一字不动
    std::fs::remove_file(dir.join("TestApp.7z")).unwrap();
    build_archive_with_top(&dir.path, "TestApp-2.0", "TestApp-2.0.7z");

    let (stdout, code) = launch_installer(&dir, "Y\r\n");
    assert_eq!(code, Some(0), "换包后安装应成功：\n{stdout}");
    assert!(stdout.contains("TestApp-2.0"), "没有回显现场推导出的顶层文件夹名：\n{stdout}");
    assert!(install_dir.join("Test App").join("a.exe").is_file(), "没有把新包解压成目标目录：\n{stdout}");
    assert!(!install_dir.join("TestApp-2.0").exists(), "顶层目录没有被重命名：\n{stdout}");
    let _ = std::fs::remove_dir_all(&install_dir);
}

/// 解压后是单顶层文件夹时，raw-config 必须提供 --rename_dir：生成期报错，不产出注定中止的脚本。
#[test]
fn single_top_folder_requires_rename_dir() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("need-rd");
    build_archive(&dir.path);
    let output = run(
        &["raw-config", "-zf", ".\\TestApp.7z", "-uzp", "*", "-ipd", ":TEMP:\\gis3-need-rd"],
        &dir.path,
    );
    assert_eq!(output.status.code(), Some(1), "{}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("--rename_dir"), "{text}");
    assert!(!dir.join("Setup.ps1").exists(), "不应写出注定中止的脚本");
}

#[test]
fn launcher_is_written_alongside_the_script() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("launcher");
    build_archive(&dir.path);
    let output =
        run(&["programs", "-zf", ".\\TestApp.7z", "-uzp", "*", "-pf", "Test App"], &dir.path);
    assert_eq!(output.status.code(), Some(0));

    let bytes = std::fs::read(dir.join("Setup.cmd")).expect("未生成 Setup.cmd 启动层");
    assert_eq!(
        bytes,
        b"@ECHO OFF\r\nPOWERSHELL -ExecutionPolicy Bypass -NoProfile -File \"%~dpn0.ps1\"\r\n",
        "启动层内容与约定不一致"
    );
    assert_ne!(&bytes[..3], b"\xEF\xBB\xBF", "启动层绝不能带 BOM");
}

/// 路径里的半角单引号不能让启动层失效：`-File` 的参数只经过 Windows 命令行解析，
/// 不交给 PowerShell 的脚本解析器，所以 `'` 无需转义。
#[test]
fn launcher_survives_single_quotes_in_the_path() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("quote-it's here");
    build_archive(&dir.path);
    let install_dir = std::env::temp_dir().join(format!("gis3-quote-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&install_dir);
    let ipd = format!(":TEMP:\\{}", install_dir.file_name().unwrap().to_string_lossy());

    let output = run(
        &[
            "raw-config",
            "-zf",
            ".\\TestApp.7z",
            "-uzp",
            "*",
            "-ipd",
            &ipd,
            "-rd",
            "Test App",
            "-sc",
            "1",
        ],
        &dir.path,
    );
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(dir.join("Setup.cmd").is_file());

    // 从别的工作目录用 cmd 拉起启动层，模拟双击
    let answer = dir.join("answer.txt");
    std::fs::write(&answer, "y\r\n").unwrap();
    let result = launcher_command(&dir.join("Setup.cmd"))
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::from(std::fs::File::open(&answer).unwrap()))
        .output()
        .expect("无法启动 cmd.exe");
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert_eq!(result.status.code(), Some(0), "启动层失败：\n{stdout}");
    assert!(stdout.contains("全部完成！"), "脚本没有跑到结束：\n{stdout}");
    assert!(install_dir.join("Test App").join("a.exe").is_file(), "带单引号的路径下没有解压出文件");
    let _ = std::fs::remove_dir_all(&install_dir);
}

/// Path 里没有 7za.exe 时，生成的脚本应从注册表解析完整版 7-Zip 的 7z.exe：
/// 以只含 powershell.exe 所在目录的 PATH 拉起安装，脚本只能靠注册表找到解压程序。
#[test]
fn generated_script_falls_back_to_registry_7z() {
    if sevenzip::registry_7z_exe().is_none() {
        eprintln!("跳过：注册表里没有完整版 7-Zip");
        return;
    }
    let dir = TempDir::new("reg7z");
    build_archive(&dir.path);
    let install_dir = std::env::temp_dir().join(format!("gis3-reg7z-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&install_dir);
    let ipd = format!(":TEMP:\\{}", install_dir.file_name().unwrap().to_string_lossy());

    let output = run(
        &[
            "raw-config",
            "-zf",
            ".\\TestApp.7z",
            "-uzp",
            "*",
            "-ipd",
            &ipd,
            "-rd",
            "Test App",
            "-sc",
            "1",
        ],
        &dir.path,
    );
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));

    // 剥掉 Path 里的 7za.exe：子进程只保留 powershell.exe 所在目录
    let system_root = std::env::var_os("SystemRoot").expect("缺少 SystemRoot 环境变量");
    let powershell_dir = Path::new(&system_root).join(r"System32\WindowsPowerShell\v1.0");
    let answer = dir.join("answer.txt");
    std::fs::write(&answer, "y\r\n").unwrap();
    let result = launcher_command(&dir.join("Setup.cmd"))
        .current_dir(std::env::temp_dir())
        .env("PATH", &powershell_dir)
        .stdin(Stdio::from(std::fs::File::open(&answer).unwrap()))
        .output()
        .expect("无法启动 cmd.exe");
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert_eq!(result.status.code(), Some(0), "注册表回退安装失败：\n{stdout}");
    assert!(stdout.contains("解压程序："), "没有回显解压程序：\n{stdout}");
    assert!(install_dir.join("Test App").join("a.exe").is_file(), "注册表回退没有解压出文件");
    let _ = std::fs::remove_dir_all(&install_dir);
}

/// 生成一个定向到临时安装目录的 raw-config 安装脚本，并预置与压缩包顶层文件夹同名的
/// 目录及哨兵文件，让安装时的删除询问必然触发。
fn prepare_install_with_existing_dir(tag: &str) -> (TempDir, PathBuf, PathBuf) {
    let dir = TempDir::new(tag);
    build_archive(&dir.path);
    let install_dir = std::env::temp_dir().join(format!("gis3-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&install_dir);
    let target = install_dir.join("TestApp");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("sentinel.txt"), b"keep me").unwrap();
    let ipd = format!(":TEMP:\\{}", install_dir.file_name().unwrap().to_string_lossy());
    let output = run(
        &["raw-config", "-zf", ".\\TestApp.7z", "-uzp", "*", "-ipd", &ipd, "-rd", "Test App"],
        &dir.path,
    );
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    (dir, install_dir, target)
}

/// 构造「双击启动层」的命令：`cmd /c call "<路径>"`，调用方再补 stdin 与环境变量。
///
/// `call` 不能省：路径里带空格 (如「[03] 兴趣」) 时，`cmd /c` 会先剥掉最外层引号、再按空格
/// 切分整条命令，于是把 `.cmd` 当成一个不存在的命令直接失败 (退出码 1、stdout 为空)。
fn launcher_command(launcher: &Path) -> Command {
    let mut command = Command::new("cmd.exe");
    command.arg("/c").arg("call").arg(launcher);
    command
}

/// 以给定 stdin 拉起 Setup.cmd (模拟双击)，返回 stdout 与退出码。
fn launch_installer(dir: &TempDir, input: &str) -> (String, Option<i32>) {
    let answer = dir.path.join("answer.txt");
    std::fs::write(&answer, input).unwrap();
    let result = launcher_command(&dir.path.join("Setup.cmd"))
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::from(std::fs::File::open(&answer).unwrap()))
        .output()
        .expect("无法启动 cmd.exe");
    (String::from_utf8_lossy(&result.stdout).into_owned(), result.status.code())
}

/// 目录已存在时，删除确认默认否：直接回车必须中止安装且不删任何东西。
#[test]
fn delete_prompt_defaults_to_no() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let (dir, install_dir, target) = prepare_install_with_existing_dir("delno");
    let (stdout, code) = launch_installer(&dir, "\r\n");
    assert_eq!(code, Some(1), "默认回答应中止安装：\n{stdout}");
    assert!(stdout.contains("中止"), "没有中止提示：\n{stdout}");
    assert!(target.join("sentinel.txt").is_file(), "默认回答竟然删除了目录");
    let _ = std::fs::remove_dir_all(&install_dir);
}

/// 拒绝删除后不再询问下一处目录：两处待删目录也只弹一次确认。
#[test]
fn delete_prompt_is_asked_once() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let (dir, install_dir, target) = prepare_install_with_existing_dir("delonce");
    let renamed = install_dir.join("Test App");
    std::fs::create_dir_all(&renamed).unwrap();
    std::fs::write(renamed.join("sentinel.txt"), b"keep me").unwrap();
    let (stdout, code) = launch_installer(&dir, "\r\n");
    assert_eq!(code, Some(1), "默认回答应中止安装：\n{stdout}");
    assert_eq!(stdout.matches("确定删除？").count(), 1, "拒绝后不应再询问第二处目录：\n{stdout}");
    assert!(target.join("sentinel.txt").is_file(), "默认回答竟然删除了目录");
    assert!(renamed.join("sentinel.txt").is_file(), "默认回答竟然删除了目录");
    let _ = std::fs::remove_dir_all(&install_dir);
}

/// 明确回答 y (删除 y + 继续 y) 才会删除旧目录并完成安装。
#[test]
fn delete_prompt_accepts_explicit_yes() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let (dir, install_dir, target) = prepare_install_with_existing_dir("delyes");
    let (stdout, code) = launch_installer(&dir, "y\r\ny\r\n");
    assert_eq!(code, Some(0), "明确确认应完成安装：\n{stdout}");
    assert!(stdout.contains("全部完成！"), "脚本没有跑到结束：\n{stdout}");
    assert!(!target.exists(), "旧目录没有被删除");
    assert!(install_dir.join("Test App").join("a.exe").is_file(), "没有解压出新文件");
    let _ = std::fs::remove_dir_all(&install_dir);
}

#[test]
fn output_file_without_ps1_extension_is_rejected() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("bad-output");
    build_archive(&dir.path);
    let output = run(
        &[
            "raw-config",
            "-zf",
            ".\\TestApp.7z",
            "-uzp",
            "*",
            "-ipd",
            ":TEMP:\\x",
            "-O",
            ".\\Setup.txt",
        ],
        &dir.path,
    );
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("必须以 .ps1 结尾"), "{text}");
    assert!(!dir.join("Setup.txt").exists(), "校验失败时不应写出半套产物");
    assert!(!dir.join("Setup.cmd").exists(), "校验失败时不应写出半套产物");
}

#[test]
fn golden_programs_preset() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("golden-programs");
    build_archive(&dir.path);
    let output = run(
        &[
            "programs",
            "-zf",
            ".\\TestApp.7z",
            "-uzp",
            "*",
            "-pf",
            "Test App",
            "-psd",
            "Test App",
            "-st",
            "Test App/a.exe",
            "-sn",
            "Test",
        ],
        &dir.path,
    );
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    check_golden("programs.ps1", &std::fs::read(dir.join("Setup.ps1")).unwrap());
}

#[test]
fn golden_raw_config_with_special_characters() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("golden-raw");
    build_archive(&dir.path);
    let output = run(
        &[
            "raw-config",
            "-zf",
            ".\\TestApp.7z",
            "-uzp",
            "*",
            "-ipd",
            ":TEMP:\\gis3-raw-test",
            "-rd",
            "MAME Plus! (x) & y",
            "-st",
            "MAME Plus! (x) & y/a.exe",
            "-sn",
            "MAME Plus!",
            "-sc",
            "1",
            "-O",
            ".\\Setup.raw.ps1",
        ],
        &dir.path,
    );
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    check_golden("raw-config.ps1", &std::fs::read(dir.join("Setup.raw.ps1")).unwrap());
    // -O 指定别的名字时，启动层跟着改名为同名的 .cmd
    assert!(dir.join("Setup.raw.cmd").is_file(), "启动层名没有跟着 -O 走");
    assert!(!dir.join("Setup.cmd").exists(), "不应在别处多生成一个启动层");
}

#[test]
fn generated_script_is_valid_powershell() {
    if !has_tool() {
        eprintln!("跳过：未找到可用的解压程序");
        return;
    }
    let dir = TempDir::new("syntax");
    build_archive(&dir.path);
    let output =
        run(&["programs", "-zf", ".\\TestApp.7z", "-uzp", "*", "-pf", "Test App"], &dir.path);
    assert_eq!(output.status.code(), Some(0));

    let script = dir.join("Setup.ps1");
    let command = format!(
        "$errors = $null; $null = [System.Management.Automation.Language.Parser]::ParseFile('{}', [ref]$null, [ref]$errors); \
         if ($errors.Count -gt 0) {{ $errors | ForEach-Object {{ $_.Message }}; exit 1 }}; exit 0",
        script.display()
    );
    let result = Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-Command", &command])
        .output();
    let Ok(result) = result else {
        eprintln!("跳过：无法启动 powershell.exe");
        return;
    };
    assert!(
        result.status.success(),
        "生成的脚本语法有误：\n{}",
        String::from_utf8_lossy(&result.stdout)
    );
}
