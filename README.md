# 拾页 Shiye

**让每一次有价值的 AI 对话，都有一个归处。**

拾页是一款用 Rust 和 GTK4 构建的轻量级 Linux Markdown 阅读器。复制 AI 的回答，粘贴即可阅读和保存。每篇对话都是本地的 `.md` 文件，可以用文件夹分类，也可以用其他编辑器打开。

无需登录 · 离线使用 · 代码高亮 · 数学公式 · 三种阅读主题

## 三步上手

1. **选文件夹**。首次启动时，选择一个本地文件夹存放对话。
2. **粘贴回答**。在 ChatGPT 中复制回答，回到拾页按 **Ctrl+V**。拾页会自动命名并保存文件。再次粘贴，回答会作为独立内容块追加到同一篇对话。
3. **换个话题**。复制新回答后按 **Ctrl+Shift+V**，直接另建一篇对话。想分类保存，可以先在左栏选好子文件夹。

![拾页暖白主题，左侧按文件夹整理对话，右侧展示代码高亮和数学公式](docs/reader.png)

## 下载运行

[下载 Linux x86_64 版](https://github.com/ddddddavid66/Shiye/releases/latest)。在 Assets 中选择 `Shiye-v版本号-linux-x86_64.tar.gz`，解压后打开 `Shiye` 文件夹，双击 `shiye` 或在该目录运行 `./shiye`。无需安装 Rust。

推荐 Ubuntu 26.04 或兼容系统。缺少运行库时，在 Ubuntu 26.04 上执行 `sudo apt install libgtk-4-1 libgtksourceview-5-0 fonts-noto-cjk`。GitHub 自动生成的 Source code 压缩包仅包含源码。

## 从源码安装

在 Linux 上准备好 Rust 与 Cargo（支持 Rust 2024）、Git、pkg-config、GTK 4.14+ 和 GtkSourceView 5.18+ 的开发库，以及中文字体。首次构建需要联网下载依赖。

```sh
git clone https://github.com/ddddddavid66/Shiye.git
cd Shiye
cargo run --release --locked
```

以后可直接在项目目录运行 `./target/release/shiye`。

## 整理和阅读

- 点击左栏的子目录可展开或收起它，同时切换下一次新建文件的位置。点击文件打开对话。文件名旁的菜单可重命名、在资料目录中移动文件或移到系统回收站。
- 点击回答标题或箭头折叠正文。鼠标移入回答后，标题右侧可以复制 Markdown、编辑、上下移动或删除该内容块。编辑窗口内按 Ctrl+V 是普通文字粘贴，点击保存写回。
- 右上角切换暖白、冷白、夜间模式。正常关闭后恢复目录、文件、字号、侧栏、主题和每篇对话的阅读位置。

| 快捷键 | 阅读区动作 |
| --- | --- |
| Ctrl+V | 追加到当前文件，空白页新建 |
| Ctrl+Shift+V | 新建文件并粘贴 |
| Ctrl+B | 展开或隐藏侧栏 |
| Ctrl+O | 更换资料目录 |
| Ctrl+加号 / 减号 | 调整字号 |
| Ctrl+Q | 关闭窗口 |

## 保存与备份

- 每个对话是一份 UTF-8 的 .md 文件。复制整个资料文件夹即可备份正文。设置和进度另存于 `$XDG_CONFIG_HOME/shiye/preferences.json`，默认在 `~/.config/shiye/` 下。
- 内容块之间用 Markdown 分隔线和隐藏注释 `<!-- shiye:answer -->` 标记。用其他工具编辑时请保留注释。没有标记的现有文件作为一个内容块打开。
- 本地写入采用同目录临时文件再替换。检测到磁盘上已有其他修改时会提示，避免直接覆盖。遇到写入错误请先复制原文或另存。外部移动的文件可刷新左侧文件树后重新打开。
- 粘贴时优先使用 Markdown，浏览器选区带有 HTML 时可尝试转换。缺失的公式或排版信息无法从纯文本完整还原。远程图片仅显示地址和说明，程序不会自动联网下载。
- 支持美元符号和反斜杠括号形式的行内、独立公式，遇到无法排版的表达式显示原文。代码高亮使用系统语法库，未识别语言和超过约 100 KB 的代码块保留纯代码。
- 长对话按内容块分批显示。默认使用 Cairo 降低图形驱动初始化开销。需要试用系统图形加速时可设置 `GSK_RENDERER=gl` 启动。

## 开发与测试

本机验证环境为 Rust 1.101、GTK 4.24、GtkSourceView 5.22。应先安装相应开发库和 pkg-config。

```sh
cargo build --release --locked
cargo test --release --locked
cargo clippy --release --all-targets -- -D warnings
./target/release/shiye
```

如果本机 sccache 不可用，可以给构建命令添加 `RUSTC_WRAPPER=` 前缀。首次构建需获取依赖，已编译的程序离线运行。

窗口集成测试使用专用 Xvfb 显示和临时文件夹，测试会写入该显示的剪贴板。只在隔离显示内运行，例如已安装 xvfb-run 时使用下列命令。

```sh
xvfb-run -a sh -c 'GDK_BACKEND=x11 GSK_RENDERER=cairo GDK_DISABLE=gl,vulkan SHIYE_ISOLATED_DISPLAY="$DISPLAY" cargo test --release roundtrip -- --ignored --nocapture'
```

## 文件引用

有蓝色下划线的文件名可以点击，悬停可查看路径。只有蓝色文字表示没有可用的链接。阅读器识别网页地址、常见文档的绝对路径、file URI 和相对于当前 Markdown 文件的路径。复制网页内容时会尝试保留文件按钮中的路径。若原文只有文件名，可以把文件放在对话所在目录后重新打开，或在回答编辑窗口中写成 `[讲义.pptx](</完整路径/讲义.pptx>)`。
