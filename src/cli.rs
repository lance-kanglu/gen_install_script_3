//! 命令行界面：手写参数解析、帮助渲染与五个子命令的流程。
//!
//! 参考项目用 Typer，参数是 `-zf` 这种多字符短选项，clap 不支持；这里手写解析器以保持
//! 完全一致的接口与中文帮助。

use std::collections::HashMap;
use std::path::Path;

use crate::analyze::{Shape, analyze_zip};
use crate::console;
use crate::errors::Error;
use crate::glob::glob;
use crate::normalize::{normalize_param, normalize_wildcard_param, strip_folder_prefix};
use crate::script::{PROGRAM_NAME, ScriptParams, version, write_script};

const DESCRIPTION: &str = "简易安装脚本生成工具，使用 raw-config 子命令直接指定各个参数，使用其他子命令调用预设；\
输入环境变量时，请使用 : 代替 % 防止展开；--zip_file 与 --unzip_pattern 可直接使用 * 与 ? 通配符，\
其余参数不允许；生成 Setup.ps1 的同时会在同目录生成同名的 Setup.cmd 启动层";

const HELP_ZF: &str = "要解压的压缩包；请输入相对路径 (相对于当前工作路径，建议以 . 开头)，可以使用 * 与 ? 通配符进行匹配";
const HELP_UZP: &str = "要解压的具体文件；可以使用 * 与 ? 通配符进行匹配";
const HELP_UZP_TOP: &str =
    "要解压的具体文件；可以使用 * 与 ? 通配符进行匹配；此模式下要求解压后必须为一个单独文件夹";
const HELP_UZP_NOTOP: &str =
    "要解压的具体文件；可以使用 * 与 ? 通配符进行匹配；此模式下要求解压后不能为一个单独文件夹";
const HELP_IPD: &str = "父安装目录；也就是压缩包的解压目录";
const HELP_RD: &str = "子安装目录；请输入一个文件夹名；只在解压出一个单独文件夹时，才会生效，实际操作是将那个单独文件夹重命名为这里指定的名称";
const HELP_PSD: &str = "欲加入 %Path% 的目录路径；请输入相对路径，不要以 . 开头 (相对于父安装目录 --install_parent_dir)；留空则不添加环境变量；如果要添加的路径就是父安装目录，请输入 .";
const HELP_PSD_PROGRAMS: &str = "欲加入 %Path% 的目录路径；请输入相对路径，以子安装目录 --program_folder 开头；留空则不添加环境变量";
const HELP_ST: &str = "欲创建桌面快捷方式的文件路径；请输入相对路径，不要以 . 开头 (相对于父安装目录 --install_parent_dir)；留空则不创建快捷方式";
const HELP_ST_PROGRAMS: &str = "欲创建桌面快捷方式的文件路径；请输入相对路径，以子安装目录 --program_folder 开头；留空则不创建快捷方式";
const HELP_SN: &str = "桌面快捷方式的名称；留空则和目标文件名称一致";
const HELP_PS: &str = "后处理脚本路径；可为 .cmd 或 .ps1；请输入相对路径 (相对于 --zip_file 所在目录，建议以 . 开头)；留空则表示没有后续脚本";
const HELP_PF_TOP: &str =
    "子安装目录；请输入一个文件夹名；此模式下解压出的那个单独文件夹将被重命名为这里指定的名称";
const HELP_PF_NOTOP: &str =
    "子安装目录；请输入一个文件夹名；此模式下将在父安装目录下创建这里指定的文件夹";
const HELP_SC: &str = "当值为 1 时，会跳过对父安装目录、解压后那个单独文件夹与子安装目录的检查，留空则不跳过；执行检查时，若目录已存在，会在明确确认后将其删除 (默认否，仅回答 y 才删)";
const HELP_O: &str = "输出文件保存路径；必须以 .ps1 结尾；留空则在当前工作路径下创建 Setup.ps1；同时会在同目录生成同名的 .cmd 启动层";

const ABOUT_RAW_CONFIG: &str = "结合参数生成简易安装脚本 Setup.ps1";
const ABOUT_PROPS: &str = "根据 Props 预设结合参数生成简易安装脚本 Setup.ps1；此模式下父安装目录固定为 %LocalAppData%\\Props 且将加入 %Path%，若已经加入则忽略";
const ABOUT_PROGRAMS: &str = "根据 Programs 预设结合参数生成简易安装脚本 Setup.ps1；此模式下父安装目录固定为 %LocalAppData%\\Programs";
const ABOUT_PROGRAMS_NOTOP: &str = "根据 ProgramsNotop 预设结合参数生成简易安装脚本 Setup.ps1，所谓 Notop 针对的就是最外层没有一个单独的文件夹的压缩包；此模式下父安装目录固定为 %LocalAppData%\\Programs";
const ABOUT_GAMES: &str = "根据 Games 预设结合参数生成简易安装脚本 Setup.ps1；此模式下父安装目录固定为 %LocalAppData%\\Programs\\Games";

const DEFAULT_OUTPUT: &str = ".\\Setup.ps1";

const COMMANDS: &[(&str, &str)] = &[
    ("raw-config", ABOUT_RAW_CONFIG),
    ("props", ABOUT_PROPS),
    ("programs", ABOUT_PROGRAMS),
    ("programs-notop", ABOUT_PROGRAMS_NOTOP),
    ("games", ABOUT_GAMES),
];

struct OptSpec {
    short: &'static str,
    long: &'static str,
    required: bool,
    help: &'static str,
}

const fn opt(
    short: &'static str,
    long: &'static str,
    required: bool,
    help: &'static str,
) -> OptSpec {
    OptSpec { short, long, required, help }
}

/// 入口：按第一个参数分派子命令。
///
/// `argv` 含第 0 项 (程序自身路径)。无参数运行打印帮助并返回成功，与参考项目一致。
pub fn dispatch(argv: &[String]) -> Result<(), Error> {
    let program = argv
        .first()
        .and_then(|item| Path::new(item).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .map(|name| strip_exe_suffix(&name))
        .unwrap_or_else(|| "Gen-InstallScript3".to_string());
    let args: Vec<String> = argv.iter().skip(1).cloned().collect();
    let Some((command, rest)) = args.split_first() else {
        print_main_help(&program);
        return Ok(());
    };
    match command.as_str() {
        "-h" | "--help" => {
            print_main_help(&program);
            Ok(())
        }
        "-v" | "--version" => {
            console::println(&format!("{PROGRAM_NAME} {}", version()));
            Ok(())
        }
        "raw-config" => raw_config(&program, rest, &args),
        "props" => props(&program, rest, &args),
        "programs" => programs(&program, rest, &args),
        "programs-notop" => programs_notop(&program, rest, &args),
        "games" => games(&program, rest, &args),
        other => {
            Err(Error::Usage(format!("没有 {other} 这个子命令！运行 {program} --help 查看帮助")))
        }
    }
}

fn raw_config(program: &str, args: &[String], argv: &[String]) -> Result<(), Error> {
    const SPECS: &[OptSpec] = &[
        opt("-zf", "--zip_file", true, HELP_ZF),
        opt("-uzp", "--unzip_pattern", true, HELP_UZP),
        opt("-ipd", "--install_parent_dir", true, HELP_IPD),
        opt("-rd", "--rename_dir", false, HELP_RD),
        opt("-psd", "--path_sub_dir", false, HELP_PSD),
        opt("-st", "--shortcut_target", false, HELP_ST),
        opt("-sn", "--shortcut_name", false, HELP_SN),
        opt("-ps", "--post_script", false, HELP_PS),
        opt("-sc", "--skip_check", false, HELP_SC),
        opt("-O", "--output_file", false, HELP_O),
    ];
    let Some(values) = parse_options(program, "raw-config", ABOUT_RAW_CONFIG, args, SPECS)? else {
        return Ok(());
    };
    let zip_file = normalize_wildcard_param("--zip_file", &value_of(&values, "-zf"), '/', '\\')?;
    let unzip_pattern =
        normalize_wildcard_param("--unzip_pattern", &value_of(&values, "-uzp"), '\\', '/')?;
    let install_parent_dir =
        normalize_param("--install_parent_dir", &value_of(&values, "-ipd"), '/', '\\')?;
    let rename_dir = normalize_param("--rename_dir", &value_of(&values, "-rd"), '/', '\\')?;
    let path_sub_dir = normalize_param("--path_sub_dir", &value_of(&values, "-psd"), '/', '\\')?;
    let shortcut_target =
        normalize_param("--shortcut_target", &value_of(&values, "-st"), '/', '\\')?;
    let shortcut_name = normalize_param("--shortcut_name", &value_of(&values, "-sn"), '/', '\\')?;
    let post_script = normalize_param("--post_script", &value_of(&values, "-ps"), '/', '\\')?;
    let skip_check = normalize_param("--skip_check", &value_of(&values, "-sc"), '/', '\\')?;
    let output_file = values.get("-O").cloned().unwrap_or_default();
    let output_file = if output_file.is_empty() { DEFAULT_OUTPUT.to_string() } else { output_file };

    let resolved = first_match(&zip_file)?;
    let shape = analyze_zip(&resolved, &unzip_pattern)?;
    if !shape.matched {
        return Err(Error::User(
            "指定的 --unzip_pattern 有误，在压缩包中匹配不到任何文件！".to_string(),
        ));
    }
    // 内嵌的仍是原参数 (含通配符)，由安装时的 Get-ExistingPath 解析
    generate(
        argv,
        program,
        &zip_file,
        &unzip_pattern,
        &install_parent_dir,
        &path_sub_dir,
        &shortcut_target,
        &shortcut_name,
        &post_script,
        &rename_dir,
        &skip_check,
        &shape,
        &output_file,
    )
}

fn props(program: &str, args: &[String], argv: &[String]) -> Result<(), Error> {
    const SPECS: &[OptSpec] = &[
        opt("-zf", "--zip_file", true, HELP_ZF),
        opt("-uzp", "--unzip_pattern", true, HELP_UZP_NOTOP),
        opt("-ps", "--post_script", false, HELP_PS),
    ];
    let Some(values) = parse_options(program, "props", ABOUT_PROPS, args, SPECS)? else {
        return Ok(());
    };
    let zip_file = normalize_wildcard_param("--zip_file", &value_of(&values, "-zf"), '/', '\\')?;
    let unzip_pattern =
        normalize_wildcard_param("--unzip_pattern", &value_of(&values, "-uzp"), '\\', '/')?;
    let post_script = normalize_param("--post_script", &value_of(&values, "-ps"), '/', '\\')?;
    preset_flow(
        argv,
        program,
        &zip_file,
        &unzip_pattern,
        "%LocalAppData%\\Props",
        false,
        ".",
        "",
        "",
        &post_script,
        "",
        "1",
        None,
    )
}

fn programs(program: &str, args: &[String], argv: &[String]) -> Result<(), Error> {
    const SPECS: &[OptSpec] = &[
        opt("-zf", "--zip_file", true, HELP_ZF),
        opt("-uzp", "--unzip_pattern", true, HELP_UZP_TOP),
        opt("-pf", "--program_folder", true, HELP_PF_TOP),
        opt("-psd", "--path_sub_dir", false, HELP_PSD_PROGRAMS),
        opt("-st", "--shortcut_target", false, HELP_ST_PROGRAMS),
        opt("-sn", "--shortcut_name", false, HELP_SN),
        opt("-ps", "--post_script", false, HELP_PS),
    ];
    let Some(values) = parse_options(program, "programs", ABOUT_PROGRAMS, args, SPECS)? else {
        return Ok(());
    };
    let zip_file = normalize_wildcard_param("--zip_file", &value_of(&values, "-zf"), '/', '\\')?;
    let unzip_pattern =
        normalize_wildcard_param("--unzip_pattern", &value_of(&values, "-uzp"), '\\', '/')?;
    let program_folder = normalize_param("--program_folder", &value_of(&values, "-pf"), '/', '\\')?;
    let path_sub_dir = normalize_param("--path_sub_dir", &value_of(&values, "-psd"), '/', '\\')?;
    let shortcut_target =
        normalize_param("--shortcut_target", &value_of(&values, "-st"), '/', '\\')?;
    let shortcut_name = normalize_param("--shortcut_name", &value_of(&values, "-sn"), '/', '\\')?;
    let post_script = normalize_param("--post_script", &value_of(&values, "-ps"), '/', '\\')?;
    preset_flow(
        argv,
        program,
        &zip_file,
        &unzip_pattern,
        "%LocalAppData%\\Programs",
        true,
        &path_sub_dir,
        &shortcut_target,
        &shortcut_name,
        &post_script,
        &program_folder,
        "",
        None,
    )
}

fn programs_notop(program: &str, args: &[String], argv: &[String]) -> Result<(), Error> {
    const SPECS: &[OptSpec] = &[
        opt("-zf", "--zip_file", true, HELP_ZF),
        opt("-uzp", "--unzip_pattern", true, HELP_UZP_NOTOP),
        opt("-pf", "--program_folder", true, HELP_PF_NOTOP),
        opt("-psd", "--path_sub_dir", false, HELP_PSD_PROGRAMS),
        opt("-st", "--shortcut_target", false, HELP_ST_PROGRAMS),
        opt("-sn", "--shortcut_name", false, HELP_SN),
        opt("-ps", "--post_script", false, HELP_PS),
    ];
    let Some(values) = parse_options(program, "programs-notop", ABOUT_PROGRAMS_NOTOP, args, SPECS)?
    else {
        return Ok(());
    };
    let zip_file = normalize_wildcard_param("--zip_file", &value_of(&values, "-zf"), '/', '\\')?;
    let unzip_pattern =
        normalize_wildcard_param("--unzip_pattern", &value_of(&values, "-uzp"), '\\', '/')?;
    let program_folder = normalize_param("--program_folder", &value_of(&values, "-pf"), '/', '\\')?;
    let mut path_sub_dir =
        normalize_param("--path_sub_dir", &value_of(&values, "-psd"), '/', '\\')?;
    let mut shortcut_target =
        normalize_param("--shortcut_target", &value_of(&values, "-st"), '/', '\\')?;
    let shortcut_name = normalize_param("--shortcut_name", &value_of(&values, "-sn"), '/', '\\')?;
    let post_script = normalize_param("--post_script", &value_of(&values, "-ps"), '/', '\\')?;
    if !path_sub_dir.is_empty() {
        let stripped = strip_folder_prefix(&path_sub_dir, &program_folder);
        if stripped == path_sub_dir {
            return Err(Error::User(format!(
                "指定的 --path_sub_dir 有误，必须以 {program_folder}\\ 开头 (相对于父安装目录 %LocalAppData%\\Programs)！"
            )));
        }
        path_sub_dir = if stripped.is_empty() { ".".to_string() } else { stripped };
    }
    if !shortcut_target.is_empty() {
        let stripped = strip_folder_prefix(&shortcut_target, &program_folder);
        if stripped == shortcut_target {
            return Err(Error::User(format!(
                "指定的 --shortcut_target 有误，必须以 {program_folder}\\ 开头 (相对于父安装目录 %LocalAppData%\\Programs)！"
            )));
        }
        shortcut_target = stripped;
    }
    let install_parent_dir = format!("%LocalAppData%\\Programs\\{program_folder}");
    preset_flow(
        argv,
        program,
        &zip_file,
        &unzip_pattern,
        &install_parent_dir,
        false,
        &path_sub_dir,
        &shortcut_target,
        &shortcut_name,
        &post_script,
        "",
        "",
        None,
    )
}

fn games(program: &str, args: &[String], argv: &[String]) -> Result<(), Error> {
    const SPECS: &[OptSpec] = &[
        opt("-zf", "--zip_file", true, HELP_ZF),
        opt("-uzp", "--unzip_pattern", true, HELP_UZP_TOP),
        opt("-pf", "--program_folder", true, HELP_PF_TOP),
        opt("-st", "--shortcut_target", false, HELP_ST_PROGRAMS),
        opt("-sn", "--shortcut_name", false, HELP_SN),
        opt("-ps", "--post_script", false, HELP_PS),
    ];
    let Some(values) = parse_options(program, "games", ABOUT_GAMES, args, SPECS)? else {
        return Ok(());
    };
    let zip_file = normalize_wildcard_param("--zip_file", &value_of(&values, "-zf"), '/', '\\')?;
    let unzip_pattern =
        normalize_wildcard_param("--unzip_pattern", &value_of(&values, "-uzp"), '\\', '/')?;
    let program_folder = normalize_param("--program_folder", &value_of(&values, "-pf"), '/', '\\')?;
    let shortcut_target =
        normalize_param("--shortcut_target", &value_of(&values, "-st"), '/', '\\')?;
    let shortcut_name = normalize_param("--shortcut_name", &value_of(&values, "-sn"), '/', '\\')?;
    let post_script = normalize_param("--post_script", &value_of(&values, "-ps"), '/', '\\')?;
    preset_flow(
        argv,
        program,
        &zip_file,
        &unzip_pattern,
        "%LocalAppData%\\Programs\\Games",
        true,
        "",
        &shortcut_target,
        &shortcut_name,
        &post_script,
        &program_folder,
        "",
        None,
    )
}

/// 展开 `--zip_file` 的通配符并取最后一个匹配；匹配不到即报错。
fn first_match(zip_file: &str) -> Result<String, Error> {
    let matches = glob(zip_file);
    matches
        .into_iter()
        .next_back()
        .ok_or_else(|| Error::User("指定的 --zip_file 有误，找不到任何文件！".to_string()))
}

/// 各预设的公共流程；参数必须已经过 `normalize_param` 规范化。
#[allow(clippy::too_many_arguments)]
fn preset_flow(
    argv: &[String],
    program: &str,
    zip_file: &str,
    unzip_pattern: &str,
    install_parent_dir: &str,
    expects_single_top: bool,
    path_sub_dir: &str,
    shortcut_target: &str,
    shortcut_name: &str,
    post_script: &str,
    rename_dir: &str,
    skip_check: &str,
    output_path: Option<&str>,
) -> Result<(), Error> {
    let resolved = first_match(zip_file)?;
    let shape = analyze_zip(&resolved, unzip_pattern)?;
    if !shape.matched {
        return Err(Error::User(
            "指定的 --unzip_pattern 有误，在压缩包中匹配不到任何文件！".to_string(),
        ));
    }
    if expects_single_top && !shape.is_single {
        return Err(Error::User(
            "结合 --zip_file 和 --unzip_pattern 来看，解压后不是只会生成一个文件夹，这不符合本预设的要求！"
                .to_string(),
        ));
    }
    if !expects_single_top && shape.is_single {
        return Err(Error::User(
            "结合 --zip_file 和 --unzip_pattern 来看，解压后只会生成一个文件夹，这不符合本预设的要求！"
                .to_string(),
        ));
    }
    // 内嵌的仍是原参数 (含通配符)，由安装时的 Get-ExistingPath 解析
    generate(
        argv,
        program,
        zip_file,
        unzip_pattern,
        install_parent_dir,
        path_sub_dir,
        shortcut_target,
        shortcut_name,
        post_script,
        rename_dir,
        skip_check,
        &shape,
        output_path.unwrap_or(DEFAULT_OUTPUT),
    )
}

/// 组装参数并写出脚本。
#[allow(clippy::too_many_arguments)]
fn generate(
    argv: &[String],
    program: &str,
    zip_file: &str,
    unzip_pattern: &str,
    install_parent_dir: &str,
    path_sub_dir: &str,
    shortcut_target: &str,
    shortcut_name: &str,
    post_script: &str,
    rename_dir: &str,
    skip_check: &str,
    shape: &Shape,
    output_path: &str,
) -> Result<(), Error> {
    let params = ScriptParams {
        zip_file,
        unzip_pattern,
        install_parent_dir,
        path_sub_dir,
        shortcut_target,
        shortcut_name,
        post_script,
        rename_dir,
        skip_check,
        is_single: shape.is_single,
        top_level_folder: &shape.top,
    };
    write_script(&params, argv, program, output_path)
}

fn value_of(values: &HashMap<&'static str, String>, key: &str) -> String {
    values.get(key).cloned().unwrap_or_default()
}

/// 展示与回显时去掉 `.exe` 后缀，`Gen-InstallScript3 --help` 比带后缀更干净。
fn strip_exe_suffix(name: &str) -> String {
    if name.to_ascii_lowercase().ends_with(".exe") {
        return name[..name.len() - 4].to_string();
    }
    name.to_string()
}

/// 解析一个子命令的选项；打印帮助时返回 `None`。
fn parse_options(
    program: &str,
    command: &str,
    about: &str,
    args: &[String],
    specs: &[OptSpec],
) -> Result<Option<HashMap<&'static str, String>>, Error> {
    let mut values: HashMap<&'static str, String> = HashMap::new();
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "-h" || arg == "--help" {
            print_command_help(program, command, about, specs);
            return Ok(None);
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value.to_string())),
            None => (arg, None),
        };
        let Some(spec) = specs.iter().find(|spec| spec.short == flag || spec.long == flag) else {
            return Err(Error::Usage(format!(
                "没有 {arg} 这个选项！运行 {program} {command} --help 查看帮助"
            )));
        };
        let value = match inline {
            Some(value) => value,
            None => {
                index += 1;
                match args.get(index) {
                    Some(value) => value.clone(),
                    None => {
                        return Err(Error::Usage(format!(
                            "选项 {} 后面缺少参数值！运行 {program} {command} --help 查看帮助",
                            spec.long
                        )));
                    }
                }
            }
        };
        values.insert(spec.short, value);
        index += 1;
    }
    for spec in specs {
        if spec.required && !values.contains_key(spec.short) {
            return Err(Error::Usage(format!(
                "缺少必填选项 {} / {}！运行 {program} {command} --help 查看帮助",
                spec.short, spec.long
            )));
        }
    }
    Ok(Some(values))
}

fn print_main_help(program: &str) {
    console::println(&format!("用法：{program} [选项] 子命令 [子命令选项]"));
    console::println("");
    for line in wrap(DESCRIPTION, "  ", HELP_WIDTH) {
        console::println(&line);
    }
    console::println("");
    console::println("选项：");
    console::println("  -v, --version    打印版本信息");
    console::println("  -h, --help       显示帮助信息");
    console::println("");
    console::println("子命令：");
    for (name, about) in COMMANDS {
        console::println(&format!("  {name}"));
        for line in wrap(about, "      ", HELP_WIDTH) {
            console::println(&line);
        }
    }
}

fn print_command_help(program: &str, command: &str, about: &str, specs: &[OptSpec]) {
    console::println(&format!("用法：{program} {command} [选项]"));
    console::println("");
    for line in wrap(about, "  ", HELP_WIDTH) {
        console::println(&line);
    }
    console::println("");
    console::println("选项：");
    for spec in specs {
        let required = if spec.required { " (必填)" } else { "" };
        console::println(&format!("  {}, {}{}", spec.short, spec.long, required));
        for line in wrap(spec.help, "      ", HELP_WIDTH) {
            console::println(&line);
        }
    }
}

const HELP_WIDTH: usize = 78;

/// 中文按两列宽度计算，贪心折行；折行只发生在"块"之间，不会把 `--install_parent_dir`
/// 这类英文标识符从中间劈开。
fn wrap(text: &str, indent: &str, width: usize) -> Vec<String> {
    let available = width.saturating_sub(display_width(indent)).max(16);
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_width = 0usize;
    for chunk in split_chunks(text) {
        let chunk_width = display_width(&chunk);
        let whitespace = chunk.chars().all(char::is_whitespace);
        // 行尾不收标点：宁可稍微超宽，也不要把右括号、句号甩到下一行开头
        let breakable = chunk.chars().next().is_none_or(|ch| !is_closing_punctuation(ch));
        if current_width + chunk_width > available && !current.is_empty() && breakable {
            lines.push(current.trim_end().to_string());
            current = String::new();
            current_width = 0;
            if whitespace {
                continue;
            }
        }
        current.push_str(&chunk);
        current_width += chunk_width;
    }
    if !current.trim_end().is_empty() {
        lines.push(current.trim_end().to_string());
    }
    lines.into_iter().map(|line| format!("{indent}{line}")).collect()
}

/// 把文本切成折行单元：空白各自成块，全角字符各自成块，连续的半角非空白字符成一块。
fn split_chunks(text: &str) -> Vec<String> {
    let mut chunks: Vec<String> = Vec::new();
    let mut run = String::new();
    for ch in text.chars() {
        if ch.is_whitespace() || char_width(ch) == 2 {
            if !run.is_empty() {
                chunks.push(std::mem::take(&mut run));
            }
            chunks.push(ch.to_string());
        } else {
            run.push(ch);
        }
    }
    if !run.is_empty() {
        chunks.push(run);
    }
    chunks
}

fn display_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

fn char_width(ch: char) -> usize {
    let code = ch as u32;
    let wide = matches!(code,
        0x1100..=0x115F
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x20000..=0x3FFFD
    );
    if wide { 2 } else { 1 }
}

fn is_closing_punctuation(ch: char) -> bool {
    matches!(ch, '，' | '。' | '、' | '；' | '：' | '！' | '？' | ')' | '）' | '》' | '」' | '』')
}

#[cfg(test)]
mod tests {
    use super::{HELP_PSD_PROGRAMS, HELP_WIDTH, dispatch, display_width, wrap};

    fn to_vec(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn no_arguments_prints_help_successfully() {
        assert!(dispatch(&to_vec(&["Gen-InstallScript3.exe"])).is_ok());
    }

    #[test]
    fn version_and_help_succeed() {
        assert!(dispatch(&to_vec(&["prog", "--version"])).is_ok());
        assert!(dispatch(&to_vec(&["prog", "--help"])).is_ok());
        assert!(dispatch(&to_vec(&["prog", "programs", "--help"])).is_ok());
    }

    #[test]
    fn unknown_command_is_a_usage_error() {
        let error = dispatch(&to_vec(&["prog", "nope"])).unwrap_err();
        assert_eq!(error.exit_code(), 2);
        assert!(error.to_string().contains("没有 nope 这个子命令"));
    }

    #[test]
    fn missing_required_option_is_a_usage_error() {
        let error = dispatch(&to_vec(&["prog", "programs", "-zf", ".\\a.7z"])).unwrap_err();
        assert_eq!(error.exit_code(), 2);
        assert!(error.to_string().contains("缺少必填选项 -uzp"));
    }

    #[test]
    fn unknown_option_is_a_usage_error() {
        let error = dispatch(&to_vec(&["prog", "props", "-zz"])).unwrap_err();
        assert_eq!(error.exit_code(), 2);
        assert!(error.to_string().contains("没有 -zz 这个选项"));
    }

    #[test]
    fn forbidden_character_is_reported_before_glob() {
        // 通配符只允许出现在 --zip_file / --unzip_pattern，-pf 里照旧拒绝
        let error =
            dispatch(&to_vec(&["prog", "programs", "-zf", ".\\*.7z", "-uzp", "*", "-pf", "*"]))
                .unwrap_err();
        assert_eq!(error.exit_code(), 1);
        assert!(
            error.to_string().contains("是通配符，只能用于 --zip_file 与 --unzip_pattern"),
            "{error}"
        );
    }

    #[test]
    fn cmd_special_characters_pass_validation() {
        // 只校验到"找不到压缩包"这一步，说明字符校验已经放过
        let error = dispatch(&to_vec(&[
            "prog",
            "programs",
            "-zf",
            ".\\no-such.7z",
            "-uzp",
            "*",
            "-pf",
            "MAME Plus! (x) & y",
        ]))
        .unwrap_err();
        assert!(error.to_string().contains("找不到任何文件"), "{error}");
    }

    #[test]
    fn wrapping_keeps_closing_punctuation_on_the_same_line() {
        let lines = wrap("中文字符测试一二三四五六七八九十", "  ", 12);
        assert!(lines.iter().all(|line| line.starts_with("  ")));
        let text: String = lines.iter().map(|line| line.trim_start()).collect();
        assert_eq!(text, "中文字符测试一二三四五六七八九十");
    }

    #[test]
    fn wrapping_never_splits_ascii_identifiers() {
        let lines = wrap(HELP_PSD_PROGRAMS, "      ", HELP_WIDTH);
        let text = lines.join("\n");
        assert!(text.contains("--program_folder"), "英文标识符被劈开了：\n{text}");
        assert!(lines.iter().all(|line| display_width(line) <= HELP_WIDTH + 2), "{lines:?}");
    }
}
