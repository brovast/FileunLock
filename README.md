# FileunLock

> 简洁、专注的压缩包与文档密码恢复工具 —— 使用 Rust + GPUI Kit 重构，原生无边框窗口、深色 / 浅色主题、CPU 多线程 + GPU 加速。

FileunLock 用于**恢复你本人拥有或已获授权**的加密文件密码。所有计算都在本机完成，文件与密码不会离开你的磁盘，也不会上传。

![FileunLock 深色主题](docs/screenshots/recovery-dark.png)

![FileunLock 浅色主题](docs/screenshots/recovery-light.png)

---

## 功能特性

### 恢复能力

| 项目 | 说明 |
| --- | --- |
| 支持格式 | ZIP（ZipCrypto / WinZip AES-128/192/256）、7Z（AES-256）、RAR（RAR4 / RAR5）、PDF、Office（docx / xlsx / pptx / doc / ppt） |
| 恢复模式 | 暴力破解、字典破解、掩码破解、AI 智能、混合破解、GPU 加速 |
| 字符集 | 23 种内置组合（数字、大小写字母、符号及其组合）+ 自定义字符集 |
| 掩码 | `?l` `?u` `?d` `?s` `?a` `??`，支持任意固定字符 |
| 字典 | 内置常用弱密码字典；支持外部 UTF-8 字典（每行一个密码）；可选扩展变体（年份、常用后缀、首字母大写） |
| GPU | Hashcat 优先；未安装 Hashcat 时 ZIP 自动使用内置 **wgpu** GPU 内核（ZipCrypto + WinZip AES），其余格式回退 CPU |
| 断点续跑 | CPU 任务每秒自动保存进度，再次选择同一文件自动恢复参数并从断点继续 |
| 批量队列 | 多文件队列持久化，按当前参数依次处理 |
| 结果报告 | 找到密码后自动保存报告到 `%APPDATA%\FileUnLock\results\`，包含密码、长度、熵值、尝试次数与耗时 |
| 密码分析 | 恢复成功后显示密码长度、估算熵值与强度等级 |
| 统计 | 记录最近 100 条恢复历史（文件、格式、模式、结果、尝试次数、耗时） |

### 桌面体验

- **原生无边框窗口**：自绘标题栏与 Windows 最小化 / 最大化还原 / 关闭按钮，支持拖动、双击最大化、Aero Snap 与边缘拖拽缩放
- **深色 / 浅色主题**：一键切换（Ctrl+T），设置持久化
- **多页面布局**：恢复 / 批量队列 / 统计 / 工具箱 / 设置 / 帮助，左侧导航 + 底部状态栏（CPU、内存、运行状态）
- **系统托盘**：关闭窗口后驻留托盘，右键可“显示主窗口 / 退出 FileunLock”，双击图标恢复窗口
- **语音播报**：成功 / 失败可自定义播报文本（Windows SAPI），可选播放音乐文件
- **工具箱**：Base64 编解码、AES-256-CBC 加解密、MD5 / SHA1 / SHA256 / SHA512、系统信息、进程管理、磁盘分析
- **ECG 波形面板**：恢复页右侧实时绘制心跳波形，任务运行时切换为「监测中」并加快节拍
- **Ctrl + 滚轮连续缩放**：任意页面按住 Ctrl 滚动鼠标滚轮，在 75% – 150% 之间连续调节界面缩放（设置页仍保留四档预设）
- **新手引导弹窗**：首次启动自动弹出 5 步引导（选择文件 → 选择模式 → 调整参数 → 开始恢复 → 获取结果），支持跳过 / 上一步 / 下一步，之后可在「帮助」页随时重新打开
- **经典管理**：恢复页按钮或「帮助」页打开，集中查看当前任务状态，保存 / 恢复 / 清除断点进度，导出结果报告、复制密码，并跳转批量队列与统计
- **个性化**：作者名称、标语、联系方式；界面缩放（小 / 标准 / 大 / 特大）
- **快捷键**：Ctrl+O 选择文件 · Ctrl+T 切换主题 · Ctrl+Enter 开始 / 暂停 · Ctrl+1~6 切换页面
- **应用图标**：内嵌 `icon.ico`，任务栏与托盘使用同一图标

---

## 快速开始

### 直接使用

运行 `FileunLock_v1.0.0.exe` 即可，无需安装。

1. 点击“浏览”或把加密文件拖入窗口，程序会自动识别格式并确认加密状态。
2. 在“恢复方式”中选择模式并调整参数，左侧“空间预估”会显示候选总数与规模。
3. 点击“开始恢复”；运行中可暂停 / 继续 / 停止，CPU 任务会自动保存断点。
4. 成功后密码显示在“恢复进度”卡片中，可一键复制；报告自动保存。

### 从源码构建

环境要求：Windows 10/11 x64、Rust 1.100.1（`rust-toolchain.toml` 已固定）、MSVC 工具链。

```powershell
cargo build --release
copy target\release\fileunlock.exe FileunLock_v1.0.0.exe
```

首次构建需要从 crates.io 拉取依赖（GPUI Kit、wgpu 等），耗时数分钟。

---

## 恢复模式说明

| 模式 | 适用场景 | 说明 |
| --- | --- | --- |
| 暴力破解 | 知道长度与字符范围 | 按字符集与长度枚举全部组合 |
| 字典破解 | 弱密码 / 常见密码 | 内置字典或外部字典，可叠加年份 / 后缀 / 首字母大写变体 |
| 掩码破解 | 记得密码形状 | 例如 `?u?l?l?l?d?d?d?d` 表示首字母大写 + 3 位小写 + 4 位数字 |
| AI 智能 | 不确定用哪种 | 先尝试常用密码、年份、键盘序列与文件名变体，再按字符集顺序枚举 |
| 混合破解 | 字典未命中但范围有限 | 先字典，后暴力 |
| GPU 加速 | 需要更高吞吐 | Hashcat 调用显卡；无 Hashcat 时 ZIP 使用内置 wgpu 内核，其余回退 CPU |

**掩码语法**：`?l` 小写字母 · `?u` 大写字母 · `?d` 数字 · `?s` 符号 · `?a` 全部可打印 ASCII 字符 · `??` 字面问号；其它字符按字面固定。

**小提示**：长度每增加一位，组合数会乘以字符集大小；先用已知信息缩小范围（长度、字符集、前缀）能显著缩短时间。

---

## GPU 加速

### 内置 wgpu 内核（ZIP）

程序内置一个 wgpu 计算着色器，可直接在显卡上校验 ZIP 密码，无需任何额外软件：

- **ZipCrypto**：GPU 上完成密钥派生与 12 字节加密头校验
- **WinZip AES-128 / 192 / 256**：GPU 上完成 PBKDF2-HMAC-SHA1（1000 次迭代）与 2 字节校验值比对
- 所有 GPU 命中的候选都会再经过本地验证器完整复核，保证结果正确

### Hashcat（推荐用于更大规模）

Hashcat 官方下载：<https://hashcat.net/hashcat/>

解压后把 `hashcat.exe` 放在以下任意位置，程序启动时会自动识别：

- exe 同目录或上一级目录
- `hashcat-7.1.2\` 子目录、`bin\`、`tools\`
- 系统 `PATH`
- `C:\Program Files\hashcat\`

当前集成方式：

- **AES ZIP**：程序自动提取 `$zip2$` 哈希并交给 Hashcat（`-m 13600`，仅使用 GPU）
- **ZipCrypto ZIP**：使用内置 wgpu GPU 内核
- **RAR / 7Z / PDF**：尝试交给 Hashcat 处理，失败时自动回退 CPU
- **Office**：回退 CPU（Hashcat 需要额外的哈希提取工具）
- Hashcat 不可用或执行失败时，GPU 模式会自动回退到对应的 CPU 算法，任务不会中断

在“设置 → GPU 与 Hashcat”中可重新检测设备并导出 GPU 诊断报告（`%APPDATA%\FileUnLock\gpu_diagnostics.json`）。

---

## 数据与配置

所有用户数据保存在 `%APPDATA%\FileunLock\`：

| 文件 | 说明 |
| --- | --- |
| `config.json` | 主题、模式、字符集、长度、字典、个性化、语音、缩放等设置 |
| `progress.json` | 当前 CPU 任务的断点（找到密码或穷举完成后自动清除） |
| `batch_queue.json` | 批量队列与各项状态 |
| `stats.json` | 最近 100 条恢复历史 |
| `gpu_diagnostics.json` | 导出的 GPU / Hashcat 诊断信息 |
| `results\<文件名>_cracked.txt` | 恢复成功时自动生成的结果报告 |

---

## 快捷键

| 快捷键 | 功能 |
| --- | --- |
| `Ctrl+O` | 选择目标文件 |
| `Ctrl+T` | 切换深色 / 浅色主题 |
| `Ctrl+Enter` | 开始恢复 / 暂停 / 继续 |
| `Ctrl+1` ~ `Ctrl+6` | 切换 恢复 / 批量队列 / 统计 / 工具箱 / 设置 / 帮助 |
| `Ctrl + 滚轮` | 连续缩放界面（75% – 150%） |

---

## 项目结构

```text
├─ Cargo.toml / Cargo.lock       # 依赖与版本锁定
├─ rust-toolchain.toml           # 固定 Rust 1.100.1
├─ build.rs                      # 嵌入 icon.ico 与 Windows 版本信息
├─ icon.ico                      # 应用图标
├─ src/
│  ├─ main.rs                    # 入口：主题、窗口、快捷键、托盘
│  ├─ app.rs                     # 应用状态、任务调度、断点、导出、统计、语音
│  ├─ config.rs                  # 配置持久化
│  ├─ stats.rs                   # 历史记录与数据目录
│  ├─ batch.rs                   # 批量队列后台运行器
│  ├─ tools.rs                   # Base64 / AES / 哈希 / 系统信息 / 进程 / 磁盘
│  ├─ voice.rs                   # Windows SAPI 语音与音乐播放
│  ├─ tray.rs                    # Windows 系统托盘
│  ├─ pages/                     # 各页面渲染：恢复 / 批量 / 统计 / 工具箱 / 设置 / 帮助
│  └─ engine/
│     ├─ charset.rs              # 23 种字符集与 hashcat 掩码映射
│     ├─ mask.rs                 # 掩码解析
│     ├─ generator.rs            # 暴力 / 字典 / 掩码 / 组合候选源
│     ├─ builtin.rs              # 内置字典、变体与 AI 规则前缀
│     ├─ verifier.rs             # ZIP / 7Z / RAR / PDF / Office 校验
│     ├─ task.rs                 # 多线程 CPU 任务、暂停 / 停止 / 断点
│     ├─ hashcat.rs              # Hashcat 探测、$zip2$ 提取与任务封装
│     ├─ gpuzip.rs               # wgpu 原生 ZIP GPU 内核
│     ├─ progress.rs             # 断点持久化
│     └─ runner.rs               # CPU / Hashcat / wgpu 统一运行器
```

---

## 技术栈

- **Rust 2024** + **GPUI Kit 1.2**（GPUI + GPUI Component）
- **wgpu 31** 计算着色器（ZIP 原生 GPU）
- **zip / sevenz-rust2 / unrar-rs / lopdf / office-crypto**：纯 Rust 格式校验
- **Hashcat**（可选外部引擎）
- **windows-sys**（托盘、窗口隐藏）、**sysinfo**（系统信息 / 性能）、**aes / sha2 / md-5** 等

---

## 声明与许可

- 本工具仅用于恢复你本人拥有，或已获得明确授权的文件；请勿用于任何未经授权的访问或违法用途。
- 恢复出的密码与报告属于敏感信息，请妥善保管。
- 本项目基于 [MIT License](LICENSE) 开源，Copyright (c) 2026 brovast。
