//! 生成 `Setup.ps1` (安装脚本本体) 与 `Setup.cmd` (启动层)：模板填充、头部命令记录与文件写入。
//!
//! 与参考项目的 `Setup.cmd` 相比，这里的模板有两点结构性变化：
//!
//! 1. 不再依赖 VBS：创建桌面快捷方式改用 PowerShell 直接调 `WScript.Shell` COM 对象；
//!    写入用户环境变量 `Path` 也不再落临时文件，直接在脚本内联完成。安装过程不再产生任何
//!    临时文件。
//! 2. 每个参数值都以 PowerShell 单引号字符串字面量内嵌 (其中的 `'` 转义成 `''`)，因此
//!    `!`、`&`、`|`、`^`、`<`、`>`、`(`、`)`、`$`、`` ` ``、`;` 这类文件名里的合法字符
//!    都能原样工作 —— CMD 时代靠"拒绝字符"回避的问题，在 PowerShell 里靠"正确转义"解决。
//!
//! 脚本本体写成带 BOM 的 UTF-8 + CRLF：Windows PowerShell 5.1 对无 BOM 的文件按系统 ANSI
//! 代码页解码，中文会乱码甚至语法报错。启动层 `.cmd` 则是纯 ASCII + CRLF，且绝不能带 BOM，
//! 否则 `@ECHO OFF` 那一行会被当成命令执行。
//!
//! 兼容性：脚本只用 Windows PowerShell 5.1 就具备的能力 (Windows 10 及以上自带)，不写
//! `#Requires` 守卫，以免在自带的 5.1 上留下无谓的版本声明。

use crate::errors::Error;

/// 生成工具的展示名。
pub const PROGRAM_NAME: &str = "压缩包简易安装脚本生成工具";

/// 展示版本号：由 `Cargo.toml` 派生 (单一来源)，末位为 0 时省略 (3.2.0 → v3.2、3.0.0 →
/// v3)，与 README 的版本写法一致；不再单独维护一份字符串，避免两处漂移。
pub fn version() -> String {
    let mut parts: Vec<&str> = env!("CARGO_PKG_VERSION").split('.').collect();
    while parts.len() > 1 && parts.last() == Some(&"0") {
        parts.pop();
    }
    format!("v{}", parts.join("."))
}

/// 生成 `Setup.ps1` 所需的全部参数。
pub struct ScriptParams<'a> {
    pub zip_file: &'a str,
    pub unzip_pattern: &'a str,
    pub install_parent_dir: &'a str,
    pub path_sub_dir: &'a str,
    pub shortcut_target: &'a str,
    pub shortcut_name: &'a str,
    pub post_script: &'a str,
    pub rename_dir: &'a str,
    pub skip_check: &'a str,
    pub is_single: bool,
    pub top_level_folder: &'a str,
}

/// 启动层 `Setup.cmd` 的内容。
///
/// 双击 `.ps1` 时若系统执行策略为 `Restricted` 会被拦下，而 `.cmd` 不受执行策略约束。
/// 这里用 `%~dpn0.ps1` 定位同名的 PowerShell 脚本 (所以启动层必须与 `.ps1` 同名)，
/// 并显式带上 `-ExecutionPolicy Bypass`。
///
/// 用 `-File "路径"` 而不是 `-Command "& '路径'"`：`-File` 的参数只经过 Windows 命令行
/// 解析，不交给 PowerShell 的脚本解析器，所以路径里出现半角单引号、方括号等都无需转义；
/// 旧写法一旦路径含 `'` 就会被解析成残缺的字符串。路径整体用双引号包住，cmd 也不会把
/// 里面的 `&`、`|`、`<`、`>`、`(`、`)`、`^` 当成语法 (本脚本没开延迟展开，`!` 同样安全)。
pub const LAUNCHER: &str =
    "@ECHO OFF\r\nPOWERSHELL -ExecutionPolicy Bypass -NoProfile -File \"%~dpn0.ps1\"\r\n";

const TEMPLATE: &str = r##"# 本脚本由 @@GENERATOR@@ 生成！
# 完整生成命令 (可直接再次运行)：
# @@COMMAND@@
# --------------------------------

$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)

$ScriptRoot = $PSScriptRoot
if ([string]::IsNullOrEmpty($ScriptRoot)) { $ScriptRoot = (Get-Location).ProviderPath }
Set-Location -LiteralPath $ScriptRoot
try { $Host.UI.RawUI.WindowTitle = '简易安装脚本' } catch { }

$MustExit = $false

function Wait-AnyKey {
    # 输入被重定向时无人按键，直接返回，方便无人值守地跑完整个安装
    if ([Console]::IsInputRedirected) { return }
    try { $null = $Host.UI.RawUI.ReadKey('NoEcho,IncludeKeyDown') }
    catch { Start-Sleep -Seconds 2 }
}

function Stop-Script {
    Write-Host '由于以上原因，脚本中止！'
    Write-Host '请按任意键退出. . .'
    Wait-AnyKey
    exit 1
}

function Fail-And-Exit {
    param([string]$Message)
    Write-Host $Message
    Write-Host '--------------------------------'
    Write-Host ''
    Stop-Script
}

function Read-Answer {
    param([string]$Prompt)
    Write-Host $Prompt -NoNewline
    return (Read-Host)
}

# 把一个相对路径解析成真实存在的绝对路径；支持 * 与 ? 通配符 (须唯一匹配)，不存在则返回空串。
# 除 * 与 ? 之外，路径里的 [ ] 等字符一律按字面量处理。
function Get-ExistingPath {
    param([string]$Candidate)
    if ([string]::IsNullOrEmpty($Candidate)) { return '' }
    $hasWildcard = $Candidate.Contains('*') -or $Candidate.Contains('?')
    $full = $Candidate
    if (-not [System.IO.Path]::IsPathRooted($full)) { $full = Join-Path $ScriptRoot $Candidate }
    if (-not $hasWildcard) {
        try { $full = [System.IO.Path]::GetFullPath($full) } catch { }
        if (Test-Path -LiteralPath $full) { return $full }
        return ''
    }
    # PowerShell 的 -Path 会把路径里的 [ ] 当成字符集，而安装包常放在「[03] 兴趣」这类目录里，
    # 整条路径便匹配不到任何东西；这里只有 * 与 ? 该当通配符，所以目录部分一律按字面量进入
    # (-LiteralPath)，只有文件名部分当模式 (-Filter 的语义正好是只有 * 与 ? 是通配符、大小写
    # 不敏感，名字里的 [ ] 也按字面量比较)。
    $leaf = Split-Path -Leaf $full
    $dir = Split-Path -Parent $full
    if ($dir.Contains('*') -or $dir.Contains('?')) {
        # 目录名里也带通配符 (如 .\某个*目录\*.zip)：先把目录展开成真实目录，再逐个按模式取文件
        $dirPattern = $dir.Replace('[', '`[').Replace(']', '`]')
        $matched = foreach ($item in @(Get-ChildItem -Path $dirPattern -Directory -ErrorAction SilentlyContinue)) {
            Get-ChildItem -LiteralPath $item.FullName -Filter $leaf -ErrorAction SilentlyContinue
        }
    } else {
        $matched = Get-ChildItem -LiteralPath $dir -Filter $leaf -ErrorAction SilentlyContinue
    }
    $hits = @($matched | Sort-Object -Property FullName)
    if ($hits.Count -eq 1) { return $hits[0].FullName }
    if ($hits.Count -gt 1) {
        $names = ($hits | ForEach-Object { $_.Name }) -join '、'
        Fail-And-Exit "通配符 $Candidate 同时匹配到多个文件：$names！请删掉多余文件或改用更精确的通配符后重新运行"
    }
    return ''
}

# 从解压程序的条目列表里推出「解压后唯一会出现的顶层文件夹名」，推不出来返回空串。
# 判据与生成工具完全一致：条目路径按 \ 切分后取第一段，单段的目录也算顶层，
# 单段的文件说明顶层混着散文件 (那种情况就不算单顶层文件夹)。
# 这样换新版本的包 (顶层文件夹名常带着版本号) 时不必重新生成脚本，现场推导即可。
function Get-TopLevelFolder {
    param([string[]]$Listing)
    $paths = New-Object System.Collections.Generic.List[string]
    $dirs = New-Object System.Collections.Generic.List[bool]
    foreach ($line in $Listing) {
        $text = "$line"
        if ($text.StartsWith('Path = ')) {
            $paths.Add($text.Substring(7).Trim())
            $dirs.Add($false)
        } elseif ($text.StartsWith('Attributes = ') -and $paths.Count -gt 0) {
            $dirs[$paths.Count - 1] = $text.Substring(13).Contains('D')
        }
    }
    $tops = @()
    $hasBareFile = $false
    for ($i = 0; $i -lt $paths.Count; $i++) {
        $parts = $paths[$i].Split('\')
        if ($parts.Count -gt 1) {
            # 压缩包不一定会存目录条目，靠子文件反推第一段
            if ($tops -notcontains $parts[0]) { $tops += $parts[0] }
        } elseif ($dirs[$i]) {
            if ($tops -notcontains $paths[$i]) { $tops += $paths[$i] }
        } else {
            $hasBareFile = $true
        }
    }
    # 名字比较放宽成大小写不敏感：Windows 文件名本就如此，-notcontains 的语义正好合意
    if (($tops.Count -eq 1) -and (-not $hasBareFile)) { return $tops[0] }
    return ''
}

function Remove-TargetDir {
    param([string]$Dir)
    # 上一处已拒绝删除：不再询问，直接跳过，最后由调用方中止安装
    if ($script:MustExit) { return }
    if (-not (Test-Path -LiteralPath $Dir)) { return }
    Write-Host "目录 $Dir 已存在！将删除它！"
    # 默认不删除：只有明确回答 y (大小写均可) 才动手，直接回车或其他回答一律中止
    $answer = Read-Answer '确定删除？(y/N)'
    if ($answer -ne 'y') { $script:MustExit = $true; return }
    Remove-Item -LiteralPath $Dir -Recurse -Force -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $Dir) {
        Fail-And-Exit "删除目录 $Dir 失败！请检查是否有文件正被占用等问题，处理后重新运行"
    }
}

# 把目录写入用户环境变量 Path：直接写注册表，不用 SETX
# (SETX 超过 1024 字符会截断，还会把 REG_EXPAND_SZ 降级成 REG_SZ)；
# 判重按分段字面量比较，不把路径当正则。
function Add-UserPath {
    param([string]$Dir)
    if ([string]::IsNullOrWhiteSpace($Dir)) { return }
    $target = $Dir.TrimEnd('\')
    foreach ($part in ($env:Path -split ';')) {
        if ($part.TrimEnd('\') -ieq $target) { return }
    }
    try {
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
        if ($null -eq $key) { return }
        $options = [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames
        $raw = $key.GetValue('Path', '', $options)
        if ([string]::IsNullOrEmpty($raw)) { $new = $Dir } else { $new = $Dir + ';' + $raw.TrimEnd(';') }
        $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
        if ($key.GetValueNames() -contains 'Path') { $kind = $key.GetValueKind('Path') }
        $key.SetValue('Path', $new, $kind)
        $key.Close()
    } catch {
        Write-Host "写入用户环境变量 Path 失败：$($_.Exception.Message)"
        return
    }
    try {
        if (-not ('Win32.NativeMethods' -as [type])) {
            $sig = '[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Auto)] public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint Msg, UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);'
            $null = Add-Type -Namespace Win32 -Name NativeMethods -MemberDefinition $sig
        }
        $result = [UIntPtr]::Zero
        $null = [Win32.NativeMethods]::SendMessageTimeout([IntPtr]0xffff, 0x1a, [UIntPtr]::Zero, 'Environment', 2, 5000, [ref]$result)
    } catch { }
    Write-Host "已将 $Dir 加入用户环境变量 Path"
}

# 创建桌面快捷方式：直接用 WScript.Shell COM 对象，不再生成临时 VBS、不再调用 cscript。
function New-DesktopShortcut {
    param([string]$TargetPath, [string]$Name)
    $desktop = [Environment]::GetFolderPath('Desktop')
    if ([string]::IsNullOrEmpty($desktop)) { $desktop = Join-Path $env:USERPROFILE 'Desktop' }
    if ([string]::IsNullOrEmpty($Name)) { $Name = [System.IO.Path]::GetFileNameWithoutExtension($TargetPath) }
    $linkPath = Join-Path $desktop ($Name + '.lnk')
    $parentDir = [System.IO.Path]::GetDirectoryName($TargetPath)
    try {
        $shell = New-Object -ComObject WScript.Shell
        $link = $shell.CreateShortcut($linkPath)
        $link.TargetPath = $TargetPath
        $link.WorkingDirectory = $parentDir
        $link.Save()
        $null = [System.Runtime.InteropServices.Marshal]::ReleaseComObject($shell)
        Write-Host "已创建桌面快捷方式：$linkPath"
    } catch {
        Write-Host "创建桌面快捷方式失败：$($_.Exception.Message)"
    }
}

Write-Host '收集基本信息中. . .'
Write-Host ''
Write-Host '--------------------------------'

# 检查压缩档案情况：
$ZipFile = @@ZIP_FILE@@
$ZipFileResolved = Get-ExistingPath $ZipFile
if ([string]::IsNullOrEmpty($ZipFileResolved)) {
    $ZipFileResolved = Get-ExistingPath (Split-Path -Leaf $ZipFile)
}
if ([string]::IsNullOrEmpty($ZipFileResolved)) {
    Fail-And-Exit "没有找到用于安装的 $ZipFile 这个压缩档案！"
}
$ZipFile = $ZipFileResolved
Write-Host "压缩档案：$ZipFile"

# 检查要解压的具体文件的情况：
$SevenZip = ''
foreach ($name in @('7za.exe', '7za')) {
    $found = @(Get-Command -Name $name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1)
    if ($found.Count -gt 0) { $SevenZip = $found[0].Source; break }
}
# 完整版 7-Zip 的 7z.exe 通常不在 Path 里：从注册表安装信息解析，优先级排在 7za.exe 之后
if ([string]::IsNullOrEmpty($SevenZip)) {
    foreach ($key in 'HKCU:\Software\7-Zip', 'HKLM:\SOFTWARE\7-Zip', 'HKLM:\SOFTWARE\WOW6432Node\7-Zip') {
        $dir = (Get-ItemProperty -Path $key -Name Path -ErrorAction SilentlyContinue).Path
        if ([string]::IsNullOrEmpty($dir)) { continue }
        $candidate = Join-Path $dir '7z.exe'
        if (Test-Path -LiteralPath $candidate) { $SevenZip = $candidate; break }
    }
}
if ([string]::IsNullOrEmpty($SevenZip)) {
    Fail-And-Exit '没有找到 7za.exe 这个外部程序，注册表里也没有完整版 7-Zip 的 7z.exe！'
}
Write-Host "解压程序：$SevenZip"

$UnzipPattern = @@UNZIP_PATTERN@@
# 与生成工具同源的判据：-slt -ba 只输出条目块，出现 Path = 字段即匹配到文件
$listing = @(& $SevenZip l -sccUTF-8 -slt -ba $ZipFile "-i!$UnzipPattern" 2>$null)
$patternMatched = $false
foreach ($line in $listing) { if ("$line".StartsWith('Path = ')) { $patternMatched = $true; break } }
if (-not $patternMatched) {
    Fail-And-Exit "指定的 $UnzipPattern 这个解压模式无法匹配压缩档案 $ZipFile 里的任何文件！"
}
Write-Host "解压模式：$UnzipPattern"
$MultiFiles = @@MULTI_FILES@@
# 下面那个字面量是生成时探测到的顶层文件夹名，这里只作回退用：
# 压缩包名与 -uzp 都可能带通配符 (为的是换新版本的包时不必重新生成脚本)，而新版本的
# 顶层文件夹名常跟着版本号变，所以优先用上面刚拿到的条目列表现场推导。
$TopLevelFolder = ''
if (-not $MultiFiles) { $TopLevelFolder = Get-TopLevelFolder $listing }
if ($TopLevelFolder -eq '') { $TopLevelFolder = @@TOP_LEVEL_FOLDER@@ }

# 检查安装路径情况：
$InstallParentDir = [Environment]::ExpandEnvironmentVariables(@@INSTALL_PARENT_DIR@@)
Write-Host "解压目录：$InstallParentDir"

# 展示添加到用户环境变量 Path 的情况：
$PathSubDir = @@PATH_SUB_DIR@@
$PathDir = ''
if ($PathSubDir -ne '') {
    $PathDir = [System.IO.Path]::GetFullPath((Join-Path $InstallParentDir $PathSubDir))
    Write-Host "环境目录：$PathDir"
}

# 展示创建快捷方式的情况：
$ShortcutTarget = @@SHORTCUT_TARGET@@
$ShortcutTargetFullName = ''
if ($ShortcutTarget -ne '') {
    $ShortcutTargetFullName = Join-Path $InstallParentDir $ShortcutTarget
    Write-Host "快捷目标：$ShortcutTargetFullName"
}

# 展示快捷方式重命名的情况：
$ShortcutName = @@SHORTCUT_NAME@@
$ShortcutNameValid = ($ShortcutName -ne '') -and ($ShortcutTargetFullName -ne '')
if ($ShortcutNameValid) { Write-Host "快捷名称：$ShortcutName.lnk" }

# 展示后处理：
$PostScript = @@POST_SCRIPT@@
$PostScriptPath = Get-ExistingPath $PostScript
if ($PostScriptPath -ne '') { Write-Host "后续脚本：$PostScriptPath" }

$RenamedDir = @@RENAME_DIR@@
if ($MultiFiles) {
    Write-Host '注意事项：解压后会生成零散文件或文件夹'
} else {
    # 展示解压后是单文件夹的重命名情况：
    if ($RenamedDir -eq '') {
        Fail-And-Exit '没有指定变量 RenamedDir，而当前模式解压后仅生成一个文件夹，故此变量为必须！'
    }
    Write-Host "生成目录：$InstallParentDir\$TopLevelFolder"
    Write-Host "目标目录：$InstallParentDir\$RenamedDir"
    if ("$InstallParentDir\$TopLevelFolder" -ne "$InstallParentDir\$RenamedDir") {
        Write-Host '注意事项：解压后所生成的目录与目标目录不一致，将会重命名前者'
    }
}

Write-Host '--------------------------------'
Write-Host ''
$SkipCheck = @@SKIP_CHECK@@
if ($SkipCheck) {
    Write-Host '跳过目录检查已开启！'
} else {
    Write-Host '检查目录情况中. . .'
    # 检查待安装目录的情况：
    if ($MultiFiles) {
        Remove-TargetDir $InstallParentDir
    } else {
        Remove-TargetDir (Join-Path $InstallParentDir $TopLevelFolder)
        Remove-TargetDir (Join-Path $InstallParentDir $RenamedDir)
    }
    if ($MustExit) { Stop-Script }
}
if ($SkipCheck) {
    Write-Host '即将开始安装. . .'
} else {
    Write-Host '检查完毕！继续将执行安装. . .'
}
$answer = Read-Answer '确定继续？(Y/n)'
if ($answer -eq 'n') { Stop-Script }

# 开始执行安装操作：
$null = New-Item -ItemType Directory -Path $InstallParentDir -Force -ErrorAction SilentlyContinue
& $SevenZip x -sccUTF-8 -y "-o$InstallParentDir" $ZipFile "-i!$UnzipPattern"
if ($LASTEXITCODE -ne 0) {
    Fail-And-Exit "解压失败！$SevenZip 的退出码为 $LASTEXITCODE"
}
if (-not $MultiFiles) {
    if ("$InstallParentDir\$TopLevelFolder" -ne "$InstallParentDir\$RenamedDir") {
        $SourceDir = Join-Path $InstallParentDir $TopLevelFolder
        # 解压完却没有预期的顶层目录，说明包内结构与生成时不同，别把这种失败留给后面的步骤
        if (-not (Test-Path -LiteralPath $SourceDir)) {
            Fail-And-Exit "解压后没有出现预期的顶层文件夹 $TopLevelFolder！压缩包结构可能已经变化，请重新生成安装脚本"
        }
        try {
            Rename-Item -LiteralPath $SourceDir -NewName $RenamedDir -ErrorAction Stop
        } catch {
            Write-Host "重命名目录失败：$($_.Exception.Message)"
        }
    }
}
if ($PathDir -ne '') { Add-UserPath $PathDir }
if ($ShortcutTargetFullName -ne '') { New-DesktopShortcut -TargetPath $ShortcutTargetFullName -Name $ShortcutName }
if ($PostScriptPath -ne '') { & $PostScriptPath }

Write-Host ''
Write-Host '全部完成！'
Write-Host '请按任意键退出. . .'
Wait-AnyKey
exit 0
"##;

/// 把一个值转成 PowerShell 单引号字符串字面量 (单引号内的一切都是普通字符，`'` 写成 `''`)。
fn literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// 单次扫描填充模板占位符：`@@KEY@@` 从 `values` 里取值替换。
///
/// 一遍扫完，替换进去的值不会再被当作占位符展开，参数值里就算含有 `@@RENAME_DIR@@`
/// 这类字样也只是普通文本。模板里未登记的占位符原样保留，由测试抓漏。
fn fill_template(template: &str, values: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("@@") {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 2..];
        let Some(end) = tail.find("@@") else {
            out.push_str("@@");
            rest = tail;
            break;
        };
        let key = &tail[..end];
        match values.iter().find(|(name, _)| *name == key) {
            Some((_, value)) => out.push_str(value),
            None => {
                out.push_str("@@");
                out.push_str(key);
                out.push_str("@@");
            }
        }
        rest = &tail[end + 2..];
    }
    out.push_str(rest);
    out
}

fn boolean(value: bool) -> String {
    if value { "$true".to_string() } else { "$false".to_string() }
}

/// 按参考项目的规则回显命令行：首项原样，空值写成 `""`，`-flag=value` 保持等号形式，
/// 其余一律加引号。
fn quote_args(argv: &[String]) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(argv.len());
    for (index, arg) in argv.iter().enumerate() {
        if index == 0 {
            parts.push(arg.clone());
        } else if arg.is_empty() {
            parts.push("\"\"".to_string());
        } else if arg.starts_with('-') {
            match arg.split_once('=') {
                Some((flag, value)) => {
                    parts.push(format!("{flag}=\"{}\"", value.replace('"', "\"\"")));
                }
                None => parts.push(arg.clone()),
            }
        } else {
            parts.push(format!("\"{}\"", arg.replace('"', "\"\"")));
        }
    }
    parts.join(" ")
}

/// 生成脚本正文，行尾统一为 CRLF。
pub fn build_script(params: &ScriptParams, argv: &[String], program: &str) -> String {
    let mut program = program.to_string();
    if program.contains(' ') || program.contains('"') {
        program = format!("\"{}\"", program.replace('"', "\"\""));
    }
    // 回显命令写在注释行里：换行会把注释后的内容顶成脚本代码，先压掉
    let command = format!("{program} {}", quote_args(argv)).replace(['\r', '\n'], " ");
    let values: [(&str, String); 13] = [
        ("GENERATOR", format!("{PROGRAM_NAME} {}", version())),
        ("COMMAND", command),
        ("ZIP_FILE", literal(params.zip_file)),
        ("UNZIP_PATTERN", literal(params.unzip_pattern)),
        ("INSTALL_PARENT_DIR", literal(params.install_parent_dir)),
        ("PATH_SUB_DIR", literal(params.path_sub_dir)),
        ("SHORTCUT_TARGET", literal(params.shortcut_target)),
        ("SHORTCUT_NAME", literal(params.shortcut_name)),
        ("POST_SCRIPT", literal(params.post_script)),
        ("RENAME_DIR", literal(params.rename_dir)),
        ("SKIP_CHECK", boolean(params.skip_check == "1")),
        ("MULTI_FILES", boolean(!params.is_single)),
        ("TOP_LEVEL_FOLDER", literal(params.top_level_folder)),
    ];
    let text = fill_template(TEMPLATE, &values);
    let body = text.trim_end_matches(['\r', '\n']);
    let mut lines: Vec<String> =
        body.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()).collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    format!("{}\r\n", lines.join("\r\n"))
}

/// 写出脚本文件：带 BOM 的 UTF-8 + CRLF。
pub fn write_script(
    params: &ScriptParams,
    argv: &[String],
    program: &str,
    output_path: &str,
) -> Result<(), Error> {
    // 先校验启动层路径，避免只写出半套产物
    let launcher = launcher_path(output_path)?;
    let text = build_script(params, argv, program);
    let mut bytes: Vec<u8> = Vec::with_capacity(text.len() + 3);
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(output_path, bytes)
        .map_err(|err| Error::User(format!("写入 {output_path} 失败！以下为错误详情：\n{err}")))?;
    std::fs::write(&launcher, LAUNCHER)
        .map_err(|err| Error::User(format!("写入 {launcher} 失败！以下为错误详情：\n{err}")))?;
    Ok(())
}

/// 由 `.ps1` 输出路径推出同名的 `.cmd` 启动层路径。
///
/// 启动层靠 `%~dpn0.ps1` 定位脚本本体，所以输出名必须以 `.ps1` 结尾，否则启动层必然指向
/// 一个不存在的文件。
pub fn launcher_path(output_path: &str) -> Result<String, Error> {
    if !output_path.to_ascii_lowercase().ends_with(".ps1") {
        return Err(Error::User(
            "指定的 --output_file 有误，必须以 .ps1 结尾！随附的 .cmd 启动层要用 %~dpn0.ps1 定位同名脚本"
                .to_string(),
        ));
    }
    Ok(format!("{}.cmd", &output_path[..output_path.len() - 4]))
}

#[cfg(test)]
mod tests {
    use super::{
        LAUNCHER, PROGRAM_NAME, ScriptParams, build_script, fill_template, launcher_path, literal,
        quote_args, version,
    };

    pub(crate) fn sample<'a>() -> ScriptParams<'a> {
        ScriptParams {
            zip_file: ".\\MayeNano-*.zip",
            unzip_pattern: "MayeNano-*/*",
            install_parent_dir: "%LocalAppData%\\Programs",
            path_sub_dir: "Maye Nano",
            shortcut_target: "Maye Nano\\Maye Nano.exe",
            shortcut_name: "Maye",
            post_script: "",
            rename_dir: "Maye Nano",
            skip_check: "",
            is_single: true,
            top_level_folder: "MayeNano-5.5.1.260409",
        }
    }

    #[test]
    fn single_quotes_are_escaped() {
        assert_eq!(literal("O'Brien"), "'O''Brien'");
        assert_eq!(literal("MAME Plus!"), "'MAME Plus!'");
        assert_eq!(literal("A & B (C) | D"), "'A & B (C) | D'");
        assert_eq!(literal("$env:Path `n ;"), "'$env:Path `n ;'");
    }

    #[test]
    fn template_placeholders_are_all_replaced() {
        let text = build_script(&sample(), &["main.rs".to_string()], "Gen-InstallScript3");
        assert!(!text.contains("@@"), "还有未替换的占位符");
        assert!(text.contains("$ZipFile = '.\\MayeNano-*.zip'"));
        assert!(text.contains("$MultiFiles = $false"));
        assert!(text.contains("$SkipCheck = $false"));
        assert!(text.contains(&format!("# 本脚本由 {PROGRAM_NAME} {} 生成！", version())));
        assert!(!text.contains('\u{ff08}'), "正文里不允许出现全角圆括号");
    }

    #[test]
    fn placeholder_lookalikes_in_values_are_not_expanded() {
        // 值里的 @@KEY@@ 只是普通文本：单次扫描不允许参数值注入占位符
        let mut params = sample();
        params.rename_dir = "@@RENAME_DIR@@";
        params.zip_file = ".\\@@UNZIP_PATTERN@@.zip";
        let text = build_script(&params, &["main.rs".to_string()], "Gen-InstallScript3");
        assert!(text.contains("$RenamedDir = '@@RENAME_DIR@@'"), "{text}");
        assert!(text.contains("$ZipFile = '.\\@@UNZIP_PATTERN@@.zip'"), "{text}");
    }

    #[test]
    fn top_level_folder_is_derived_at_install_time() {
        let text = build_script(&sample(), &["main.rs".to_string()], "Gen-InstallScript3");
        assert!(text.contains("function Get-TopLevelFolder"), "{text}");
        // 现场推导在前，生成时探测到的名字退居回退值：换新版本的包 (顶层文件夹名变了) 不必重新生成
        assert!(text.contains("$TopLevelFolder = Get-TopLevelFolder $listing"), "{text}");
        assert!(text.contains("$TopLevelFolder = 'MayeNano-5.5.1.260409'"), "{text}");
        // 结构真变了的时候要响亮地失败，而不是把重命名失败咽下去
        assert!(text.contains("解压后没有出现预期的顶层文件夹"), "{text}");
    }

    #[test]
    fn unknown_placeholders_are_left_for_the_tests_to_catch() {
        assert_eq!(fill_template("a @@NOPE@@ b", &[("KEY", "v".to_string())]), "a @@NOPE@@ b");
        assert_eq!(fill_template("@@KEY@@", &[("KEY", "v".to_string())]), "v");
        assert_eq!(fill_template("x @@KEY", &[("KEY", "v".to_string())]), "x @@KEY");
    }

    #[test]
    fn script_starts_with_the_header_and_has_no_requires() {
        let text = build_script(&sample(), &["main.rs".to_string()], "Gen-InstallScript3");
        assert!(text.starts_with("# 本脚本由 "), "第一行应是头部注释");
        assert!(!text.contains("#Requires"), "不再写 #Requires 守卫");
    }

    #[test]
    fn launcher_is_ascii_crlf_and_without_bom() {
        assert_eq!(
            LAUNCHER,
            "@ECHO OFF\r\nPOWERSHELL -ExecutionPolicy Bypass -NoProfile -File \"%~dpn0.ps1\"\r\n"
        );
        assert!(LAUNCHER.is_ascii());
        assert!(!LAUNCHER.starts_with('\u{feff}'));
    }

    #[test]
    fn launcher_path_mirrors_the_script_name() {
        assert_eq!(launcher_path(".\\Setup.ps1").unwrap(), ".\\Setup.cmd");
        assert_eq!(launcher_path("out\\My App.PS1").unwrap(), "out\\My App.cmd");
        assert!(launcher_path(".\\Setup.cmd").is_err());
        assert!(launcher_path(".\\Setup").is_err());
    }

    #[test]
    fn crlf_and_no_trailing_spaces() {
        let text = build_script(&sample(), &["main.rs".to_string()], "Gen-InstallScript3");
        assert!(text.ends_with("\r\n"));
        for line in text.split("\r\n") {
            assert_eq!(line.trim_end(), line, "行尾不应有空白：{line}");
        }
    }

    #[test]
    fn command_line_is_recorded() {
        // argv 不含程序自身路径：第 0 项是子命令，原样回显
        let argv = vec![
            "programs".to_string(),
            "-zf".to_string(),
            ".\\Setup.7z".to_string(),
            "-pf".to_string(),
            String::new(),
        ];
        assert_eq!(quote_args(&argv), "programs -zf \".\\Setup.7z\" -pf \"\"");
    }
}
