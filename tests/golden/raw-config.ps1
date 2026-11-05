# 本脚本由 压缩包简易安装脚本生成工具 v3.3.1 生成！
# 完整生成命令 (可直接再次运行)：
# Gen-InstallScript3 raw-config -zf ".\TestApp.7z" -uzp "*" -ipd ":TEMP:\gis3-raw-test" -rd "MAME Plus! (x) & y" -st "MAME Plus! (x) & y/a.exe" -sn "MAME Plus!" -sc "1" -O ".\Setup.raw.ps1"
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
$ZipFile = '.\TestApp.7z'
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

$UnzipPattern = '*'
# 与生成工具同源的判据：-slt -ba 只输出条目块，出现 Path = 字段即匹配到文件
$listing = @(& $SevenZip l -sccUTF-8 -slt -ba $ZipFile "-i!$UnzipPattern" 2>$null)
$patternMatched = $false
foreach ($line in $listing) { if ("$line".StartsWith('Path = ')) { $patternMatched = $true; break } }
if (-not $patternMatched) {
    Fail-And-Exit "指定的 $UnzipPattern 这个解压模式无法匹配压缩档案 $ZipFile 里的任何文件！"
}
Write-Host "解压模式：$UnzipPattern"
$MultiFiles = $false
# 下面那个字面量是生成时探测到的顶层文件夹名，这里只作回退用：
# 压缩包名与 -uzp 都可能带通配符 (为的是换新版本的包时不必重新生成脚本)，而新版本的
# 顶层文件夹名常跟着版本号变，所以优先用上面刚拿到的条目列表现场推导。
$TopLevelFolder = ''
if (-not $MultiFiles) { $TopLevelFolder = Get-TopLevelFolder $listing }
if ($TopLevelFolder -eq '') { $TopLevelFolder = 'TestApp' }

# 检查安装路径情况：
$InstallParentDir = [Environment]::ExpandEnvironmentVariables('%TEMP%\gis3-raw-test')
Write-Host "解压目录：$InstallParentDir"

# 展示添加到用户环境变量 Path 的情况：
$PathSubDir = ''
$PathDir = ''
if ($PathSubDir -ne '') {
    $PathDir = [System.IO.Path]::GetFullPath((Join-Path $InstallParentDir $PathSubDir))
    Write-Host "环境目录：$PathDir"
}

# 展示创建快捷方式的情况：
$ShortcutTarget = 'MAME Plus! (x) & y\a.exe'
$ShortcutTargetFullName = ''
if ($ShortcutTarget -ne '') {
    $ShortcutTargetFullName = Join-Path $InstallParentDir $ShortcutTarget
    Write-Host "快捷目标：$ShortcutTargetFullName"
}

# 展示快捷方式重命名的情况：
$ShortcutName = 'MAME Plus!'
$ShortcutNameValid = ($ShortcutName -ne '') -and ($ShortcutTargetFullName -ne '')
if ($ShortcutNameValid) { Write-Host "快捷名称：$ShortcutName.lnk" }

# 展示后处理：
$PostScript = ''
$PostScriptPath = Get-ExistingPath $PostScript
if ($PostScriptPath -ne '') { Write-Host "后续脚本：$PostScriptPath" }

$RenamedDir = 'MAME Plus! (x) & y'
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
$SkipCheck = $true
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
