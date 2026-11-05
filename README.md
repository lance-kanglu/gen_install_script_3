# 压缩包简易安装脚本生成工具

用 Rust 复刻 Gen-InstallScript2 的主要逻辑：给定一个压缩包与若干安装参数，生成一对 `Setup.cmd` + `Setup.ps1` 简易安装器。安装器自带防呆检查与 Y/n 确认，可完成**解压 → 重命名顶层文件夹 → 加入用户 `Path` → 创建桌面快捷方式 → 执行后处理脚本**的完整流程。

`Setup.ps1` 是安装脚本本体，`Setup.cmd` 是不含逻辑的启动层，只为双击而生 (见下文「启动层 Setup.cmd」)。与前任生成的 `Setup.cmd` 不同，此版本把安装逻辑整体改写成 PowerShell：`!`、`&`、`|`、`^`、`<`、`>`、`(`、`)`、`$`、`` ` ``、`'` 这些文件名里的合法字符不再需要回避，创建快捷方式也不再依赖 VBS。

> 当前版本：**v3.3.2** (版本号以 `Cargo.toml` 为准)

## 部署流程

### 依赖说明

| 程序 | 版本 | 说明 |
| --- | :-: | --- |
| `7za.exe` | 26.00 | 解压程序；生成时分析压缩包形态，生成的 `Setup.ps1` 安装时解压；需要放进 `Path` |
| 7-Zip | — | 完整版安装；未单独配备 `7za.exe` 时，生成与安装会从注册表安装信息解析其 `7z.exe` (优先级排在 `7za.exe` 之后) |
| Windows PowerShell | 5.1 | 运行生成的 `Setup.ps1`；Windows 10 及以上自带，无需另行安装 |
| Rust | ≥1.85 | 编译本工具 (可选，直接用现成 exe 则不需要) |

### 具体步骤

```bash
# 1. 克隆项目到本地
git clone <仓库地址>
cd gen_install_script_3

# 2. 编译，产物为 target\release\Gen-InstallScript3.exe
cargo build --release

# 3. 跑一遍测试套件 (可选，需要 7za.exe 与 powershell.exe)
cargo test
```

部署验证：在新打开的命令提示符中输入 `Gen-InstallScript3 --version`，返回如下即部署成功：

```
压缩包简易安装脚本生成工具 v3.3.2
```

仓库自带 `utils\` 三脚本：`build.cmd` 编译并把 exe 复制到 `dist\`，`drop.cmd` 用本工具给自己生成安装包并放到桌面，`install.cmd` 一键串联并启动安装。

## 使用说明

工具提供 5 个子命令：`raw-config` 直接指定各个参数，`props`、`programs`、`programs-notop`、`games` 调用内置预设；无参数运行打印帮助。运行 `Gen-InstallScript3 --help` 或 `Gen-InstallScript3 <子命令> --help` 查看完整帮助。

每次生成都会在输出目录产出**两个同名文件**：

- `Setup.ps1`：安装脚本本体，带 BOM 的 UTF-8 + CRLF；
- `Setup.cmd`：启动层，纯 ASCII + CRLF，内容固定两行。

用 `-O` 改名时两者一起改，例如 `-O ".\Setup.raw.ps1"` 会同时得到 `Setup.raw.ps1` 与 `Setup.raw.cmd`。

### 子命令

| 子命令 | 安装位置 | 压缩包形态要求 | 说明 |
| --- | --- | --- | --- |
| `raw-config` | 自定义 `-ipd` | 任意 | 参数最全；支持 `-rd` 与 `-O`；单文件夹时 `-rd` 必填，未给时生成阶段直接报错 |
| `props` | `%LocalAppData%\Props` | 不能是单顶层文件夹 | 隐含加入 `Path`、跳过目录检查、不重命名 |
| `programs` | `%LocalAppData%\Programs` | 必须是单顶层文件夹 | 顶层文件夹重命名为 `-pf`；`-psd` / `-st` 以 `-pf` 开头 |
| `programs-notop` | `%LocalAppData%\Programs\<pf>` | 不能是单顶层文件夹 | 在 Programs 下创建 `-pf` 文件夹；`-psd` / `-st` 以 `-pf` 开头 |
| `games` | `%LocalAppData%\Programs\Games` | 必须是单顶层文件夹 | 顶层文件夹重命名为 `-pf`；无 `-psd` |

> **提示：** Notop 即「压缩包最外层没有一个单独的文件夹」(解压出散文件或散文件夹)。预设的形态要求不符时，生成阶段直接报错退出，不会生成脚本。

### 参数

| 参数 | 是否必填 | 说明 |
| --- | :-: | --- |
| `-zf, --zip_file` | 必填 | 要解压的压缩包；请输入相对路径 (相对于当前工作路径，建议以 `.` 开头)，可以直接使用 `*` 与 `?` 通配符进行匹配；通配符须唯一匹配到一个文件，命中多个时生成阶段直接报错 |
| `-uzp, --unzip_pattern` | 必填 | 要解压的具体文件；可以直接使用 `*` 与 `?` 通配符进行匹配；决定形态判定 |
| `-ipd, --install_parent_dir` | 必填 | 父安装目录；也就是压缩包的解压目录 (仅 raw-config) |
| `-pf, --program_folder` | 必填 | 子安装目录；请输入一个文件夹名 (programs / programs-notop / games) |
| `-rd, --rename_dir` | 条件必填 | 子安装目录；只在解压出一个单独文件夹时生效 (此时必填，想保留原名就填原名)，实际操作是把那个单独文件夹重命名为这里指定的名称 (仅 raw-config) |
| `-psd, --path_sub_dir` | 可选 | 欲加入 `%Path%` 的目录路径；raw-config 中输入相对路径 (要添加父安装目录本身则输入 `.`)；programs / programs-notop 中输入以子安装目录 `--program_folder` 开头的相对路径；留空则不添加环境变量 |
| `-st, --shortcut_target` | 可选 | 欲创建桌面快捷方式的文件路径；相对路径语义同 `--path_sub_dir`；留空则不创建快捷方式 |
| `-sn, --shortcut_name` | 可选 | 桌面快捷方式的名称；留空则和目标文件名称一致 |
| `-ps, --post_script` | 可选 | 后处理脚本路径；可为 `.cmd` 或 `.ps1`；相对路径 (相对于压缩包所在目录)；留空则表示没有后续脚本；存在性由安装时判断 |
| `-sc, --skip_check` | 可选 | 当值为 `1` 时跳过目录检查，留空则不跳过；执行检查时，若目录已存在，会在明确确认后将其删除 (默认否，仅回答 `y` 才删) (仅 raw-config) |
| `-O, --output_file` | 可选 | 输出文件保存路径；必须以 `.ps1` 结尾；留空则在当前工作路径下生成 `Setup.ps1`；同时会在同目录生成同名的 `.cmd` 启动层 (仅 raw-config) |
| `-v, --version` | 可选 | 打印版本信息 |

### 示例

```bash
# Programs 预设：压缩包解压后必须是单独的一个文件夹，重命名为 NirCmd 并把 NirCmd 目录加入 Path
Gen-InstallScript3 programs -zf ".\Setup.7z" -uzp "*" -pf "NirCmd" -psd "NirCmd"

# Programs 预设 + 桌面快捷方式：-st 以 -pf 开头
Gen-InstallScript3 programs -zf ".\MayeNano-*.zip" -uzp "MayeNano-*/*" -pf "Maye Nano" -st "Maye Nano/Maye Nano.exe" -sn "Maye"

# 多卷 7z：-zf 指向第一卷
Gen-InstallScript3 programs -zf ".\MayeNano-*.7z.001" -uzp "*" -pf "Maye Nano"

# ProgramsNotop 预设：dist 内容直接打包，PATH 加安装目录下的 bin
Gen-InstallScript3 programs-notop -zf ".\OpenCC-*.zip" -uzp "*" -pf "OpenCC" -psd "OpenCC/bin"

# raw-config 直接指定各参数，并输出到指定文件
Gen-InstallScript3 raw-config -zf ".\qres.zip" -uzp "*.exe" -ipd ":LocalAppData:\Props" -psd "." -sc "1" -O ".\Setup.ps1"
```

> **注意：** 输入环境变量时，请使用 `:` 代替 `%` 防止展开；`--zip_file` 与 `--unzip_pattern` 可直接使用 `*` 与 `?` 通配符 (其中 `--zip_file` 须唯一匹配到一个文件)。其余参数值直接含有 `*`、`?`、`%`、`"` 或为绝对路径时会直接报错，请改用相对路径。

### 生成的 Setup.ps1 做了什么

1. 切到脚本所在目录，打印收集到的信息 (压缩档案、解压程序、解压模式、解压目录、环境目录、快捷目标、快捷名称、后续脚本)；
2. 检查压缩包是否存在、解压程序是否可用 (先在 `Path` 中找 `7za.exe` / `7za`，找不到时从注册表安装信息解析完整版 7-Zip 的 `7z.exe`)、解压模式能否匹配到文件，任一不满足即打印原因并 `PAUSE` 退出 `1`；
3. 检查待安装目录，已存在则询问，**明确回答 `y` 才删除**，直接回车或回答其他一律中止 (`-sc 1` 或 `props` 预设跳过此步)；
4. 询问 `确定继续？(Y/n)`；
5. 建父目录 → `7za.exe` 解压 → 单文件夹时重命名 → 写入用户环境变量 `Path` → 创建桌面快捷方式 → 执行后处理脚本。

生成的脚本**不接受任何运行时参数**，所有配置在生成时确定，头部以 `#` 注释记录完整生成命令，日后改参数可直接复制重跑。

### 启动层 Setup.cmd

`Setup.cmd` 不含任何安装逻辑，内容固定为两行：

```bat
@ECHO OFF
POWERSHELL -ExecutionPolicy Bypass -NoProfile -File "%~dpn0.ps1"
```

它的存在只为一件事：**让安装包能双击运行**。PowerShell 的执行策略 (`Restricted` 等) 会拦住直接双击 `.ps1`，而 `.cmd` 不受执行策略约束；启动层用 `%~dpn0.ps1` 定位同名的脚本本体，并显式带上 `-ExecutionPolicy Bypass`，因此**双击 `Setup.cmd` 即可**，不必先改系统执行策略。

```bat
:: %~dpn0 是启动层自身的「盘符 + 路径 + 主文件名」，所以两个文件必须同名
Setup.cmd + Setup.ps1   ->  %~dpn0.ps1 指向 Setup.ps1
```

启动层用 `-File "路径"` 而不是 `-Command "& '路径'"`，**路径里出现半角单引号也照跑不误**：

| 路径形态 | `-Command "& '%~dpn0.ps1'"` | `-File "%~dpn0.ps1"` |
| --- | --- | --- |
| `C:\Tools\Setup.ps1` | 正常 | 正常 |
| `C:\it's here\Setup.ps1` | `ParserError: The string is missing the terminator: '` 退出 `1` | 正常 |
| `C:\a[b]\Setup.ps1` | 正常 | 正常 |
| `C:\A & B (x)\Setup.ps1` | 正常 | 正常 |

原因是两者的解析路径不同：`-Command` 会把那段字符串**再交给 PowerShell 的脚本解析器**，`'` 于是变成未闭合的字符串定界符；`-File` 的参数只经过 Windows 命令行解析，PowerShell 拿到的是现成的路径，不做二次解析。路径整体用双引号包住，cmd 也不会把里面的 `&`、`|`、`<`、`>`、`(`、`)`、`^` 当成语法 (本脚本没开延迟展开，`!` 同样安全)。

> **注意：** 启动层靠 `%~dpn0.ps1` 定位脚本，所以 `--output_file` 必须以 `.ps1` 结尾；给出别的扩展名会在生成阶段直接报错退出 `1`，不会只写出半套产物。

### 没写 `#Requires`，但要求 PowerShell 5.1

生成的 `Setup.ps1` 第一行就是头部注释，**不写 `#Requires -Version 5.1` 守卫**。脚本刻意只使用 Windows PowerShell 5.1 就具备的能力，因此：

- Windows 10 及以上自带的 5.1 可以直接跑，无需再装 PowerShell 7；
- 自带的 5.1 上不再有一句多余的版本声明，少一处可能在受限环境里报错的地方；
- 真拿到更老的宿主 (如 Windows 7 默认的 2.0) 时不会有友好的版本提示，而是在 `[System.Text.UTF8Encoding]::new()` 处直接报错 —— 这类系统已停止支持，不再专门兼容。

### 与 Setup.cmd 版本的差异

| 项目 | `Setup.cmd` (Gen-InstallScript2) | `Setup.ps1` + `Setup.cmd` (本项目) |
| --- | --- | --- |
| 安装逻辑所在 | 全部在 `.cmd` 里 | 全部在 `.ps1` 里，`.cmd` 只是启动层 |
| 双击运行 | 直接运行 | 双击 `Setup.cmd`，由它带 `-ExecutionPolicy Bypass` 拉起 `.ps1` |
| 安装包路径含 `'` | 不适用 | 启动层用 `-File "路径"`，`'` 无需转义 |
| 参数值里禁止的字符 | `!` `"` `&` `\|` `^` `<` `>` `(` `)` | 只剩 `%` `"` 与回车换行 (`*` `?` 仅 `--zip_file`、`--unzip_pattern` 可用) |
| 压缩包顶层文件夹名 | 同样受禁字符表约束，含 `!` 的包无法生成 | 不再校验，单引号字面量里一切原样 |
| 转义方式 | 拒绝字符 | PowerShell 单引号字面量，`'` 转义成 `''` |
| 创建快捷方式 | 生成临时 VBS 并调用 `cscript` | 直接调 `WScript.Shell` COM 对象 |
| 写入用户 `Path` | 生成临时 `.ps1` 再 `powershell -File` | 脚本内联完成 |
| 桌面路径 | `%UserProfile%\Desktop` | `[Environment]::GetFolderPath('Desktop')`，兼容重定向 |
| 解压失败 | 不检查返回值，继续建快捷方式 | 检查 `7za.exe` 退出码，非 `0` 即中止 |
| 文件编码 | UTF-8 + `CHCP 65001` + 每行补行尾空格 | 本体 UTF-8 **带 BOM**；启动层纯 ASCII **无 BOM**，都是 CRLF |
| 输入重定向 | 无法无人值守 | 输入被重定向时跳过「按任意键」，可无人值守跑完 |

## 常见问题

- **双击 `Setup.ps1` 提示「running scripts is disabled on this system」**：PowerShell 执行策略拦下了 `.ps1`。**双击同目录的 `Setup.cmd`** 即可，它已带 `-ExecutionPolicy Bypass`；也可以自己敲 `powershell -NoLogo -NoProfile -ExecutionPolicy Bypass -File .\Setup.ps1`。
- **为什么不再拦截 `!` `&` `(` `)`**：生成的脚本是 `.ps1`，参数值一律以单引号字符串字面量内嵌，这批字符在单引号里都是普通字符。CMD 时代必须拒绝它们，是因为 `SETLOCAL ENABLEDELAYEDEXPANSION` 会吞掉 `!`、未加引号的 `ECHO` / `CALL` 会把 `&` `|` `<` `>` `(` `)` 重新解释成命令分隔与重定向。
- **哪些字符仍然不能用**：`%` 请写成 `:`；`*` 与 `?` 仅 `--zip_file` 与 `--unzip_pattern` 可作通配符，其余参数一律拒绝 (它们在 Windows 文件名里本就不合法)；`"` 与回车换行一律拒绝，回车换行会打断脚本的行结构。
- **安装包放在含半角单引号 ` ' ` 的目录里**：没问题。启动层用 `-File "%~dpn0.ps1"` 定位脚本，路径不经过 PowerShell 的脚本解析器，`'`、`[`、`&`、`(`、`)` 都能正常处理 (见「启动层 Setup.cmd」一节)。
- **安装包放在带方括号的目录里 (如 `D:\资源\[03] 兴趣\...`)**：没问题。安装时按字面量进入目录，只有 `*` 与 `?` 当通配符，`[ ]` 不会被当成字符集，通配符照样能匹配到压缩包。
- **压缩包必须与 `Setup.ps1` 同目录**；解压程序须可用 (`7za.exe` 在 `Path` 中，或装有完整版 7-Zip)；打包分发时两个脚本与压缩包一起移动。
- **`7za.exe` 找不到**：生成时报 `未找到 7za.exe 这个外部程序，注册表里也没有完整版 7-Zip 的 7z.exe. . .` 退出 `2`，安装时报 `没有找到 7za.exe 这个外部程序，注册表里也没有完整版 7-Zip 的 7z.exe！` 中止。请把 `7za.exe` 放进 `Path`，或安装完整版 7-Zip (无需进 `Path`，会从注册表解析其 `7z.exe`)。
- **加 `Path` 之后当前终端没生效**：脚本已向系统广播 `WM_SETTINGCHANGE`，但已经打开的终端仍需重启才能拿到新 `Path`。

## 更新说明

### v3.3.2

**顶层文件夹名改为安装时现场推导**：

- 生成时探测到的顶层文件夹名不再当作事实，只作回退值。生成的 `Setup.ps1` 会复用校验 `-uzp` 时已经拿到的条目列表，按与生成工具完全一致的判据现场推导 (`Get-TopLevelFolder`)；
- 由此「压缩包名与 `-uzp` 都带通配符、软件更新后只换压缩包」的用法才真正成立：新版本的顶层文件夹名常跟着版本号变 (如 `scrcpy-win64-v3.3.4` → `scrcpy-win64-v3.4.0`)，换包后不必重新生成脚本，重命名仍会落到 `-pf` / `-rd` 指定的目录上；
- 推导不出来时 (顶层混着散文件，或出现多个顶层文件夹) 回退到生成时的值，行为与旧版一致；
- 解压后没有出现预期的顶层文件夹时改为明确报错并中止，不再只打一行「重命名目录失败」就继续跑完后续步骤。

### v3.3.1

**修复方括号目录下找不到压缩包**：

- 安装包放在带方括号的目录里 (如 `D:\资源\[03] 兴趣\...`) 时，`Setup.ps1` 会报「没有找到用于安装的 … 压缩档案」。原因是 `Get-ExistingPath` 把整条路径交给 `Get-ChildItem -Path`，而 PowerShell 会把 `[ ]` 当成字符集，祖先目录名一带方括号就整条路径失配；
- 现改为目录部分用 `-LiteralPath` 按字面量进入，只有文件名部分交给 `-Filter` 当模式 (其语义正好是只有 `*` 与 `?` 是通配符、大小写不敏感)；目录名自身也带通配符时，先展开目录再逐个筛选；
- 唯一匹配的判定与报错文案不变，生成期的形态分析也不受影响。

### v3.3

**通配符改为唯一匹配**：

- `--zip_file` 的通配符同时匹配到多个文件时生成阶段直接报错并列出候选，不再静默取最后一个；生成的 `Setup.ps1` 同一规则，安装时多出同匹配的文件即中止，保证装的就是生成时分析过的那个压缩包；
- 命中判定改用 `-slt -ba` 解析 `Path = ` 字段，与生成器的形态分析同源，替代按行找 `-` 的启发式；
- 这是行为变更：依赖「命中多个取最后一个」的旧用法请收紧通配符。

**生成期校验补齐**：

- 解压后是单顶层文件夹时，raw-config 的 `--rename_dir` 改为条件必填 (想保留原名就填原名)，不再产出注定在安装时中止的脚本；
- `-O` 后缀校验前移，输出名不合规时不再白跑形态分析。

**脚本与输出加固**：

- 模板占位符改单次扫描填充，参数值里的 `@@KEY@@` 字样只是普通文本，无法借替换注入占位符；回显命令行的换行压成空格，防止顶出注释行；
- 拒绝删除目录后不再重复询问第二处目录；
- 生成器输出重定向到文件或管道时剥掉 ANSI 转义序列。

**内部重构**：

- 抽出 lib target，集成测试直接复用 `src/sevenzip.rs` 的解压程序解析，删除测试侧重复实现；
- cli 参数管线改用 `Plan` + 形态约束 + 统一入口，消掉十几个参数的长参数串。

### v3.2

**支持完整版 7-Zip 的 `7z.exe`**：

- 生成器与生成的 `Setup.ps1` 查找解压程序统一为：先在 `Path` 中找 `7za.exe` / `7za`，找不到时从注册表安装信息 (`HKCU\Software\7-Zip`、`HKLM\SOFTWARE\7-Zip` 及其 32 位视图的 `Path` 值) 解析完整版 7-Zip 的 `7z.exe`，确认存在后使用；
- 只装了完整版 7-Zip、未单独配备 `7za.exe` 的机器从此开箱即用；
- 安装时会回显实际使用的解压程序，解压失败的报错也改用实际程序名。

**删除目录改为默认否**：

- 已存在目录的询问从「确定删除？(Y/n)」改为「确定删除？(y/N)」，直接回车或其他回答一律中止，只有明确回答 `y` 才删除；
- 删除后校验目录确实已消失，删除失败 (如文件被占用) 时中止安装，不再带着残留目录继续解压。

**去掉 `#` 占位符**：

- `--zip_file` 与 `--unzip_pattern` 直接支持 `*` 与 `?` 通配符，不再需要 `#` 代替 `*`；
- 其余参数值中的 `*` 与 `?` 依然拒绝 (它们本是 Windows 文件名里的非法字符)；文件名里的 `#` 从此按普通字符处理；
- 这是不兼容变更：旧命令里的 `#` 不再是通配符，请改写成 `*`。

**版本号单一来源**：

- 展示版本号改由 `Cargo.toml` 派生 (末位为 0 时省略)，不再在代码里单独维护一份。

### v3.1

**新增启动层 `Setup.cmd`**：

- 生成 `Setup.ps1` 的同时在同目录生成同名的 `Setup.cmd`，内容固定为 `@ECHO OFF` 加一句 `POWERSHELL -ExecutionPolicy Bypass -NoProfile -File "%~dpn0.ps1"`；
- 双击即可安装，不再需要先改系统执行策略 (实测 `Restricted` 下直接跑 `.ps1` 被拦下，跑 `Setup.cmd` 正常完成安装)；
- 用 `-File "路径"` 而非 `-Command "& '路径'"`：后者会把路径再交给 PowerShell 的脚本解析器，安装包放在含半角单引号 ` ' ` 的目录里就会报 `The string is missing the terminator: '`；`-File` 的参数只经过 Windows 命令行解析，这类目录现已无需改名；
- `-O` 改名时启动层跟着改，例如 `-O ".\Setup.raw.ps1"` 同时得到 `Setup.raw.ps1` 与 `Setup.raw.cmd`；输出名不以 `.ps1` 结尾时在生成阶段直接报错，避免只写出半套产物。

**去掉 `#Requires` 版本守卫**：

- `Setup.ps1` 第一行改为头部注释，不再写 `#Requires -Version 5.1`；
- 脚本仍只使用 Windows PowerShell 5.1 具备的能力，Windows 10 及以上自带的 5.1 可直接运行。

### v3

第一个正式版本。

**从 Gen-InstallScript2 复刻**：

- 同样的 5 个子命令 (`raw-config` / `props` / `programs` / `programs-notop` / `games`)、同样的参数语义与占位符写法 (`:` 代替 `%`、`#` 代替 `*`)；
- 生成时用 `7za.exe` 分析压缩包形态并把判定结果内嵌进脚本，安装时不再重复分析。

**改用生成 `Setup.ps1`**：

- 参数值以 PowerShell 单引号字面量内嵌，`!`、`&`、`|`、`^`、`<`、`>`、`(`、`)`、`$`、`` ` ``、`'` 都能原样工作，压缩包顶层文件夹名也不再受限；
- 不再生成任何临时文件：快捷方式改用 `WScript.Shell` COM 对象，`Path` 写入改为脚本内联；
- 文件以带 BOM 的 UTF-8 写出，避免 Windows PowerShell 5.1 按系统 ANSI 代码页解码导致中文乱码。
