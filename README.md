<div align="center">

<img src=".github/capybara.png" alt="Capybara" width="160">

# Capybara

**A bare-metal emulator for the Sonix SNC73410, compatible with Tamagotchi Paradise and My Lab firmware.**

https://infinition.github.io/capybara/

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/infinition/capybara?include_prereleases)](https://github.com/infinition/capybara/releases)

[English](#english) | [Français](#francais) | [简体中文](#zhongwen)

</div>

---

<a name="english"></a>

## English

Capybara runs the real factory firmware of a Tamagotchi Paradise on your
computer. It is not a reimplementation of the game. It is an ARMv7-M core
written from scratch in Rust, with the undocumented SNC73410 peripherals
modelled from measurement.

The firmware boots, the egg hatches, the clock keeps running while the window is
closed, the gauges fall, the console sleeps and wakes, and your save survives a
reboot of your computer.

My Lab firmware runs too. It gets its own shell, a landscape rectangle with
three buttons and no dial, drawn at its native 160 x 128. A folder you pick on
your computer stands in for the console's SD card.

<div align="center">
<img src="assets/screenshots/console.png" alt="Capybara running a Land edition dump" width="880">
</div>

<p align="center"><i>The console on the left, everything that drives it on the right. The shell here wears a paper of the owner's choosing.</i></p>

### What you need first

Capybara ships no game data, and never will. You supply one thing: **a flash
dump of your own console**, 16 MB, read from its memory chip.

That dump is encrypted, but you have nothing else to find. Import it and
Capybara works out its key on its own, in about a minute, with a gauge showing
how far it has got. The console starts the moment the key turns up.

<details>
<summary>How that works, if you are curious</summary>

The AES key is not the secret. It sits in the dump's load table in clear. What
is missing is a thirty two bit device value, and it does nothing but mask an
initialisation vector before one encryption pass. Everything else, key schedules
included, is computed once.

So four billion candidates remain, two AES blocks each, and the core's vector
table tells which one is right: a stack pointer in RAM followed by three odd
handler addresses. Noise does not satisfy all four at once. That runs at about
twenty six million candidates per second on eight threads.

Nothing of the key is written into the software or into this repository. Your
dump yields its own, and a key found this way is filed beside that dump, so
another dump with another key never overwrites it.

</details>

**Why it works this way.** Tamagotchi Paradise is a product still on sale, not
an abandoned one. Nothing here replaces buying it, and nothing here lets you
play without it: you must physically own a console, open it, and read its own
memory. What Capybara gives back is what you already paid for, on a screen that
does not run on a coin cell. That is the honest line, and the project holds it
even where it makes the software harder to start using.

Without a dump, the application opens and asks for one.

### Getting started

1. Download an executable from
   [Releases](https://github.com/infinition/capybara/releases), or build one.
2. Open Capybara and load your dump. It is copied into the data folder, so it
   stays available even if you move the original.
3. Wait for the gauge if your dump is encrypted. Nothing to do: the search
   starts by itself and the console boots when it finishes. If you already know
   your key, paste it in the field to skip the wait.
4. Play. The console resumes its last game on its own the next time you open it,
   like a real device switched back on.

The built-in **Help** tab explains the rest in English and French.

### What it does

**Playing.** A or Left arrow, B or Space, C or Right arrow, Up and Down turn the
dial. Held keys combine, which is how you revive a character. Every key and each
mouse button can be remapped, and the mapping is remembered.

Game mode drops the window frame and leaves the console alone on the desktop,
cut to its own shape. It can be dragged anywhere, kept above other windows, and
right-clicking it opens everything without going back to the panel.

<div align="center">
<img src="assets/screenshots/game-mode.png" alt="Game mode: the console alone on the desktop" width="360">
</div>

> **If you see a black square around the console.** Cutting the shell out of the
> desktop needs per-pixel transparency, and on Windows that is the graphics
> driver's decision, not the program's. Some cards simply do not offer a surface
> that can carry alpha, and there is nothing an application can ask for that
> changes their mind. The same binary is cut out on one machine and boxed in
> black on the next.
>
> If yours is one of those, open **Appearance** and tick **Cut the window to the
> shape of the shell**. Windows then clips the window itself and never consults
> the graphics card at all, so it works everywhere.
>
> It is a workaround, not a repair, and it shows: the cut is all or nothing per
> pixel, so the outline is crisp and slightly jagged instead of softly faded.
> That is the whole cost, and it only applies to the machines that need it.
>
> macOS composes transparency reliably and needs none of this. On Linux it
> depends on your compositor; without one, turn the transparent background off
> in the same panel and the window becomes an ordinary opaque one.

**Saves.** A slot is a game: the character, its age, its gauges, its diary. Each
dump keeps its own slots. Starting a new game asks for a name and leaves the
current one untouched on disk. A slot can be deleted, with its recovery points,
after confirmation.

**Recovery points.** Not the same thing as a save. A recovery point freezes the
whole machine, core and peripherals included, and rewinds it to the second. One
is taken every minute and kept for twelve hours. They export and import as
files.

<div align="center">
<img src="assets/screenshots/recovery-points.png" alt="Right-click menu listing recovery points by time" width="560">
</div>

<p align="center"><i>Right-click the console and pick an hour. Twelve hours of your game, minute by minute.</i></p>

**Appearance.** The shell takes your own images: background, window paper, cap,
and a cut-out mask that replaces the console silhouette. Colours, opacity,
printed word, depth, shadows, layer rotation, screen size, button size and
spacing are all adjustable, per console. Nothing is global: each console keeps
its own look.

<div align="center">
<img src="assets/screenshots/appearance-paper.png" alt="Appearance tab, with a photo used as the window paper" width="880">
</div>

<p align="center"><i>Every slider lands on the shell as you drag it. The screenshot shows a photo slid under the transparent window.</i></p>

The same tab holds the controls: which keys drive which button, and what the
three mouse buttons do when you click the screen instead of aiming at the small
buttons.

<div align="center">
<img src="assets/screenshots/appearance-controls.png" alt="Appearance tab, controls and button geometry" width="880">
</div>

**The mask** is worth a word. It is a black and white image that decides the
shape of the paper: black shows it, white hides it, and anything outside the
image is hidden too. Load this star as a mask and the paper appears as a star,
whatever the console's own silhouette is.

<div align="center">
<img src="assets/screenshots/mask-example.png" alt="A black star on white, used as a cut-out mask" width="150">
</div>

**Serial link.** The console speaks over a UART at 460800 baud, the port through
which a real device receives items or plays with another one. The controller is
modelled and a bidirectional host bridge is in place.

On macOS and Linux, choose **UART → Create virtual UART**, then **Copy path**.
The external tool opens that device path, while Capybara owns the other end.
The endpoint uses raw binary data and supports client disconnect/reconnect;
it exists until you disconnect the bridge or quit Capybara. Configure the
client for 460800 baud, 8 data bits, no parity and 1 stop bit. No change to the
console's UART protocol or to Paramix Studio is needed.

This endpoint is a pseudoterminal (PTY), suitable for Python, command-line
clients and native tools that accept an explicit device path. **Chrome on
macOS does not enumerate ordinary PTYs in its Web Serial device picker.**
Unmodified browser tools such as Paramix Studio need a system-registered
virtual serial driver or a physical serial bridge for that picker to see a
port. Creating a PTY does not install such a driver.

The existing host-port bridge remains available: a pairing tool such as
com0com can provide two COM ports, with Capybara opening one and the external
tool opening the other. Two programs cannot open the same end simultaneously.

<div align="center">
<img src="assets/screenshots/uart-connecting.png" alt="The console connecting over the serial link" width="300">
&nbsp;&nbsp;
<img src="assets/screenshots/uart-item-received.png" alt="The console unlocking an item received over the link" width="380">
</div>

<p align="center"><i>The console asks for the link, then unlocks what arrived. This baobab was sent from the computer.</i></p>

**Browser view.** A local server publishes the screen and accepts the controls,
so the console can be watched or played from a phone on the same network.

**Screen only.** The Screen only button in the inspector, or the same checkbox
in the game's right-click menu, hides the shell and shows just the LCD in a
square window. Keyboard controls still work; drag to move the window and
right-click to switch back to the shell. This choice is remembered.

**Screenshots and recording.** The Console tab and the game's right-click menu
offer Screenshot PNG, Record MP4, Record GIF and Stop recording. Captures contain
only the LCD, enlarged four times with sharp pixel edges. PNG saves the frame
at the moment the button is pressed. GIF records at 10 fps without sound;
MP4 records at 30 fps with the emulated game's audio, respecting mute, volume
and pitch. No microphone or desktop audio is recorded. MP4 requires an installed
FFmpeg; Homebrew locations are detected even when the app opens from Finder.
GIF and PNG need no external encoder. Recording finalizes in the background
after Stop; closing the app also finalizes an active recording.

### Where your files go

Everything lives in the system data folder, never next to the executable: a
program you move keeps its games, and a read-only folder blocks nothing.

| System | Folder |
|---|---|
| Windows | `%APPDATA%\Capybara\data` |
| macOS | `~/Library/Application Support/Capybara` |
| Linux | `~/.local/share/capybara` |

It holds imported dumps, saves, recovery points and serial captures. A folder
left over from an earlier name is moved there once, automatically.

### Status

| Area | State |
|---|---|
| ARMv7-M core, Thumb-2 | Runs the factory firmware faster than real time |
| Display, 128 x 128 RGB565 | Complete |
| Buttons, wheel, deep sleep and hardware wake | Complete |
| Real time clock, calendar, ageing | Complete |
| Persistent saves and recovery points | Complete |
| Sound | Complete |
| Serial link, page `0x4000B000` | UART1 modelled, host bridge at 460800 baud, needs a virtual COM pairing tool |
| Editions | All Tamagotchi Paradise editions tested (Land, Water, Sky, Jade Forest, White Glacier and Orange Tropical) |
| My Lab | Tested: boots and plays in its own landscape shell. Its SD card is read-only, served from a local folder |

If you find a bug or unexpected behaviour on any edition, please report it on [GitHub Issues](https://github.com/infinition/capybara/issues).

### Build

```
cargo build --release
```

The binary lands in `target/release/capybara`.

For an Apple Silicon macOS application bundle, run:

```sh
sh scripts/package-macos.sh
```

The result is `target/macos/Capybara.app`, with an icon and a local ad-hoc
signature. The script requires the Rust toolchain, macOS command-line tools,
and Python 3; it does not notarize or publish the application.

To create an Apple Silicon DMG after building the application bundle, run:

```sh
sh scripts/make_macos_dmg.sh
```

This creates `target/macos/Capybara-<version>-macOS.dmg`. The DMG script is a
local packaging helper and is not part of the release workflow.

### For contributors

Forty-nine probes live in `examples/`, all taking `<dump.bin> <key hex>`. They
are the instruments the reverse engineering was done with, and they stay in the
repository because the work is not finished.

- `boot_probe`, the general one: regions visited, most executed addresses,
  registers touched with the program counter that touched them.
- `mmio_releve_probe`, one line per hardware register, made to be passed to
  `diff` between two runs. This is what found the serial port.
- `table_scenes_probe`, extracts the scene table of any edition without
  executing anything. Scene numbers differ between editions; never copy one
  across.
- `watch_probe`, stops at the Nth visit of an address or the Nth change of a
  word, and returns the real call stack.
- `veille_probe`, rebuilds the sleep state and replays a wake, without waiting
  for the inactivity timeout.

Tests that need a dump read two environment variables and skip cleanly without
them:

```
export SONIX_DEVICE_KEY=0x........
export SONIX_DUMPS=<folder holding the .bin files>
```

Everything the emulator relies on was measured on the hardware, not assumed:
the pinout, the real memory map, the Sonix load table format, the AES key
derivation, and the sixteen ARMv7-M decoding faults found by running real code.

### Support

If this work is useful to you:

<a href="https://www.buymeacoffee.com/infinition"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-infinition-yellow" alt="Buy me a coffee"></a>

### Legal

Capybara is an independent work of reverse engineering for interoperability. It
is not affiliated with, endorsed by, or connected to Bandai. Tamagotchi and
Tamagotchi Paradise are trademarks of Bandai. No firmware, no ROM, no key and no
graphic or sound asset from the console is contained in this repository or in
the published executables. Everything it needs is read from a device you own.

Distributed under the GNU General Public License v3.0. See [LICENSE](LICENSE).

---

<a name="zhongwen"></a>

## 简体中文

Capybara 能在你的电脑上运行 Tamagotchi Paradise 真机出厂时的原版固件。它不是对游戏的重新实现，而是一个用 Rust 从零编写的 ARMv7-M 内核，SNC73410 上那些没有公开文档的外设，都是靠实测建模出来的。

固件会正常启动，蛋会孵化；窗口关闭后时钟照样走，各项状态值照样下降；主机会休眠和唤醒，电脑重启后存档也不会丢。

My Lab 固件同样可以运行。它有自己专属的外壳：一个横向的长方形，三个按钮，没有拨轮，按原生的 160 x 128 分辨率绘制。你在电脑上选一个文件夹，就能当作主机的 SD 卡使用。

<div align="center">
<img src="assets/screenshots/console.png" alt="Capybara 正在运行 Land 版的转储" width="880">
</div>

<p align="center"><i>左边是主机，右边是操控它的全部选项。图中的外壳衬着一张主人自选的底纸。</i></p>

### 开始之前需要准备什么

Capybara 不附带任何游戏数据，将来也不会附带。你只需要准备一样东西：**你自己主机的闪存转储**，大小 16 MiB，从主机的存储芯片中读出。

这个转储是加密的，但你不需要再去找别的东西。导入后，Capybara 会自己推算出密钥，大约需要一分钟，进度条会显示进展。密钥一找到，主机就会启动。

<details>
<summary>好奇的话，这是它的原理</summary>

AES 密钥本身并不是秘密，它以明文形式存放在转储的加载表中。真正缺少的是一个 32 位的芯片专属值，它唯一的作用是在一次加密运算之前掩盖初始化向量。其余部分，包括密钥扩展，都只需计算一次。

于是只剩下四十亿个候选值，每个只需计算两个 AES 分组，再由内核的向量表判断哪个才是正确的：一个指向 RAM 的栈指针，后面跟着三个奇数的中断处理函数地址。随机噪声不可能同时满足这四个条件。在 8 个线程上，每秒大约可以检验两千六百万个候选值。

软件和本仓库中都没有写入任何密钥信息。是你的转储给出了它自己的密钥；用这种方式找到的密钥会和对应的转储存放在一起，所以换用另一个转储和另一个密钥时，不会把它覆盖。

</details>

**为什么要这样设计。** Tamagotchi Paradise 是一款仍在销售的产品，而不是被厂商放弃的老机器。这里的任何内容都不能代替购买，没有真机也无法游玩：你必须实际拥有一台主机，把它拆开，读取它自己的存储。Capybara 还给你的，只是你已经花钱买下的东西，换到一块不靠纽扣电池供电的屏幕上。这是正当使用的底线，即使会让软件更难上手，本项目也会坚守。

没有转储时，程序打开后会提示你导入一个。

### 快速上手

1. 从 [Releases](https://github.com/infinition/capybara/releases) 下载可执行文件，或者自己编译。
2. 打开 Capybara，载入你的转储。它会被复制到数据文件夹中，即使你移动了原文件也能找到。
3. 如果转储是加密的，等进度条走完即可，什么都不用做：查找会自动开始，结束后主机自动启动。如果你已经知道自己的密钥，粘贴到输入框里就能跳过等待。
4. 开始游戏。下次打开时，主机会自动继续上一次的游戏，就像重新打开一台真机。

其余内容请看程序内置的 **帮助** 标签页，提供中文、英文和法文。

### 功能介绍

**游玩。** A 或左方向键，B 或空格键，C 或右方向键；上、下方向键转动拨轮。按住的键可以组合使用，复活角色就要这样操作。每个按键和每个鼠标按钮都可以重新绑定，设置会被记住。

游戏模式会去掉窗口边框，只留下主机本身浮在桌面上，并按外壳形状裁切。它可以拖到任意位置，可以置顶在其他窗口之上；在主机上点右键，不用回到面板就能打开所有功能。

<div align="center">
<img src="assets/screenshots/game-mode.png" alt="游戏模式：主机单独浮在桌面上" width="360">
</div>

> **如果主机周围出现黑色方块。** 要把外壳从桌面上“抠”出来，需要逐像素透明，而在 Windows 上，这由显卡驱动决定，不由程序决定。有些显卡根本不提供带透明通道的绘制表面，应用程序怎么请求都无法改变。所以同一个程序，在一台电脑上能正常抠出外壳，换一台就可能被黑色方块包住。
>
> 如果你的电脑属于这种情况，请打开 **外观**，勾选 **按外壳形状裁切窗口**。这样 Windows 会直接裁切窗口，完全不经过显卡，在所有电脑上都能正常使用。
>
> 这是变通办法，而非真正修复，效果上也看得出来：裁切是逐像素“全有或全无”的，所以轮廓会变得锐利、略带锯齿，不再柔和过渡。这就是全部代价，而且只有需要的电脑才会受影响。
>
> macOS 的透明合成很可靠，不需要以上任何设置。Linux 上则取决于你的窗口合成器；如果没有合成器，请在同一面板中关闭透明背景，窗口就会变成普通的不透明窗口。

**存档。** 一个存档位就是一局游戏：角色、年龄、状态值和日记。每个转储都有自己的存档位。开始新游戏时会先让你输入名称，当前游戏会原样保留在磁盘上。存档位可以在确认后连同它的恢复点一起删除。

**恢复点。** 和存档不是一回事。恢复点会冻结整台机器，包括内核和外设，可以精确回退到某一秒。每分钟自动创建一个，保留十二小时。恢复点可以导出和导入为文件。

<div align="center">
<img src="assets/screenshots/recovery-points.png" alt="右键菜单按时间列出恢复点" width="560">
</div>

<p align="center"><i>在主机上点右键，选一个时间。十二小时的游戏进度，精确到每一分钟。</i></p>

**外观。** 外壳可以使用你自己的图片：背景、窗口底纸、顶盖，以及用来替换主机轮廓的裁切遮罩。颜色、不透明度、印刷标题、立体感、阴影、图层旋转、屏幕大小、按钮大小和间距都可以调整，而且按主机分别设置。没有任何全局设置：每台主机都保留自己的外观。

<div align="center">
<img src="assets/screenshots/appearance-paper.png" alt="外观标签页，用一张照片作为窗口底纸" width="880">
</div>

<p align="center"><i>拖动每个滑块时，外壳上都会实时显示效果。截图中是一张衬在透明窗口下面的照片。</i></p>

同一个标签页里还有按键设置：哪些键控制哪个按钮，以及直接点击屏幕、而不是去对准小按钮时，鼠标三个按钮分别做什么。

<div align="center">
<img src="assets/screenshots/appearance-controls.png" alt="外观标签页，按键设置与按钮布局" width="880">
</div>

**遮罩** 值得单独说一句。它是一张黑白图片，决定底纸的形状：黑色区域显示底纸，白色区域隐藏底纸，图片范围以外也会隐藏。把下面这颗星星作为遮罩载入，底纸就会显示成星形，不管主机本身是什么轮廓。

<div align="center">
<img src="assets/screenshots/mask-example.png" alt="白底上的一颗黑色星星，用作裁切遮罩" width="150">
</div>

**串口连接。** 主机通过 460800 波特的 UART 通信，真机正是通过这个端口接收道具或与另一台机器联机。串口控制器已经完成建模，并接好了与电脑之间的双向桥接。

在 macOS 和 Linux 上，选择 **UART → 创建虚拟 UART**，然后点 **复制路径**。外部工具打开这个设备路径，Capybara 占用另一端。这个端点传输原始二进制数据，支持客户端断开后重连；在你断开桥接或退出 Capybara 之前它会一直存在。客户端请设置为 460800 波特、8 位数据位、无校验、1 位停止位。主机的 UART 协议和 Paramix Studio 都不需要做任何修改。

这个端点是一个伪终端（PTY），适合 Python、命令行客户端，以及可以直接指定设备路径的本地工具。**macOS 上的 Chrome 不会在 Web Serial 设备选择框里列出普通的 PTY。** 像 Paramix Studio 这样未经修改的浏览器工具，需要在系统中注册过的虚拟串口驱动，或者一个实体串口转接器，选择框里才能看到端口。创建 PTY 并不会安装这类驱动。

原有的电脑端口桥接依然可用：用 com0com 这类配对工具创建两个 COM 端口，Capybara 打开其中一个，外部工具打开另一个。两个程序不能同时打开同一端。

<div align="center">
<img src="assets/screenshots/uart-connecting.png" alt="主机正在通过串口建立连接" width="300">
&nbsp;&nbsp;
<img src="assets/screenshots/uart-item-received.png" alt="主机解锁了通过串口收到的道具" width="380">
</div>

<p align="center"><i>主机先请求连接，再解锁收到的道具。这棵猴面包树是从电脑上发送过去的。</i></p>

**浏览器查看。** 本地服务器会发布屏幕画面并接收操作，因此可以在同一网络下的手机上观看或游玩。

**仅显示屏幕。** 点击面板里的“仅显示屏幕”按钮，或勾选游戏右键菜单中的同名选项，就会隐藏外壳，只在一个方形窗口中显示液晶屏。键盘操作依然有效；拖动可以移动窗口，右键可以切换回外壳。这个选择会被记住。

**截图与录制。** “主机”标签页和游戏右键菜单中提供“截图 PNG”“录制 MP4”“录制 GIF”和“停止录制”。截取的内容只有液晶屏，放大四倍，像素边缘保持锐利。PNG 保存按下按钮那一刻的画面。GIF 以 10 fps 录制，没有声音；MP4 以 30 fps 录制，带有模拟出的游戏声音，并遵循静音、音量和音高设置。不会录入麦克风或系统声音。MP4 需要已安装 FFmpeg；即使从访达（Finder）打开程序，也能找到 Homebrew 安装的位置。GIF 和 PNG 不需要外部编码器。点击停止后，录制文件会在后台保存。关闭程序时，正在进行的录制也会自动完成。

### 文件存放位置

所有文件都存放在系统的数据文件夹中，从不放在可执行文件旁边：移动程序后游戏不会丢失，只读文件夹也不会造成问题。

| 系统 | 文件夹 |
|---|---|
| Windows | `%APPDATA%\Capybara\data` |
| macOS | `~/Library/Application Support/Capybara` |
| Linux | `~/.local/share/capybara` |

其中包含导入的转储、存档、恢复点和串口通信记录。如果还留有旧名称的文件夹，会自动迁移过来，只迁移一次。

### 开发状态

| 模块 | 状态 |
|---|---|
| ARMv7-M 内核，Thumb-2 | 运行出厂固件的速度快于实时 |
| 屏幕，128 x 128 RGB565 | 已完成 |
| 按钮、拨轮、深度休眠与硬件唤醒 | 已完成 |
| 实时时钟、日历、成长 | 已完成 |
| 持久存档与恢复点 | 已完成 |
| 声音 | 已完成 |
| 串口，页 `0x4000B000` | UART1 已建模，电脑端桥接为 460800 波特。macOS 和 Linux 可创建虚拟 UART，Windows 可用虚拟 COM 配对工具。 |
| 版本 | 全部 Tamagotchi Paradise 版本均已测试（Land、Water、Sky、Jade Forest、White Glacier 和 Orange Tropical） |
| My Lab | 已测试：可在专属横向外壳中启动和游玩。SD 卡为只读，由本地文件夹提供 |

如果你在任何版本上遇到问题或异常，欢迎在 [GitHub Issues](https://github.com/infinition/capybara/issues) 中反馈。

### 编译

```
cargo build --release
```

生成的程序位于 `target/release/capybara`。

如需构建 Apple Silicon 的 macOS 应用包，请运行：

```sh
sh scripts/package-macos.sh
```

生成结果为 `target/macos/Capybara.app`，带有图标和本地临时（ad-hoc）签名。这个脚本需要 Rust 工具链、macOS 命令行工具和 Python 3；它不会进行公证（notarize），也不会发布应用。

### 参与开发

`examples/` 中有四十九个探针程序，参数都是 `<dump.bin> <key hex>`。它们是完成逆向工程时用到的工具，由于工作还没有结束，所以保留在仓库中。

- `boot_probe`，通用探针：访问过的区域、执行次数最多的地址、被访问的寄存器以及访问它们的程序计数器。
- `mmio_releve_probe`，每个硬件寄存器输出一行，方便用 `diff` 对比两次运行。串口就是靠它找到的。
- `table_scenes_probe`，不执行任何代码，直接提取任意版本的场景表。不同版本的场景编号各不相同，千万不要跨版本照搬。
- `watch_probe`，在某个地址第 N 次被访问，或某个字第 N 次被修改时停下，并给出真实的调用栈。
- `veille_probe`，重建休眠状态并重放一次唤醒，不必等待无操作超时。

需要转储的测试会读取两个环境变量，没有设置时会直接跳过：

```
export SONIX_DEVICE_KEY=0x........
export SONIX_DUMPS=<存放 .bin 文件的文件夹>
```

模拟器依赖的一切都是在硬件上实测得到的，而不是凭空假设：引脚定义、真实的内存映射、Sonix 加载表格式、AES 密钥的推导方式，以及通过运行真实代码发现的十六处 ARMv7-M 解码错误。

### 支持作者

如果这个项目对你有帮助：

<a href="https://www.buymeacoffee.com/infinition"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-infinition-yellow" alt="Buy me a coffee"></a>

### 法律声明

Capybara 是一项以互操作为目的的独立逆向工程成果，与 Bandai 没有任何关联，也未获得其认可或授权。Tamagotchi 和 Tamagotchi Paradise 是 Bandai 的商标。本仓库及发布的可执行文件中不包含任何来自主机的固件、ROM、密钥、图像或声音素材。程序所需的一切，都从你自己拥有的设备中读取。

本项目以 GNU General Public License v3.0 许可证发布，详见 [LICENSE](LICENSE)。

---

<a name="francais"></a>

## Français

Capybara fait tourner le vrai firmware d'usine d'un Tamagotchi Paradise sur
votre ordinateur. Ce n'est pas une reimplementation du jeu. C'est un coeur
ARMv7-M ecrit de zero en Rust, avec les peripheriques non documentes du
SNC73410 modelises a la mesure.

Le firmware demarre, l'oeuf eclot, l'horloge continue de tourner fenetre
fermee, les jauges descendent, la console s'endort et se reveille, et votre
sauvegarde survit a l'extinction de l'ordinateur.

Le firmware My Lab tourne aussi. Il a sa propre coque, un rectangle paysage
avec trois boutons et sans molette, dessine dans sa resolution native de
160 x 128. Un dossier choisi sur votre ordinateur tient lieu de carte SD.

<div align="center">
<img src="assets/screenshots/console.png" alt="Capybara faisant tourner un dump de l'edition Land" width="880">
</div>

<p align="center"><i>La console a gauche, tout ce qui la commande a droite. Ici la coque porte un papier choisi par son proprietaire.</i></p>

### Ce qu'il vous faut d'abord

Capybara ne distribue aucune donnee de jeu, et ne le fera jamais. Vous
fournissez une seule chose : **un dump de la flash de votre propre console**,
16 Mo, lu sur sa puce memoire.

Ce dump est chiffre, mais vous n'avez rien d'autre a trouver. Importez le et
Capybara en deduit la cle tout seul, en une minute environ, avec une jauge qui
montre ou il en est. La console demarre des que la cle tombe.

<details>
<summary>Comment ca marche, si la question vous interesse</summary>

La cle AES n'est pas le secret. Elle est en clair dans la table de chargement du
dump. Ce qui manque est une valeur d'appareil de trente deux bits, et elle ne
sert qu'a masquer un vecteur d'initialisation avant une passe de chiffrement.
Tout le reste, cadencements de cle compris, se calcule une fois.

Restent donc quatre milliards de candidats a deux blocs AES chacun, et la table
des vecteurs du coeur pour dire lequel est le bon : un pointeur de pile en
memoire vive, puis trois adresses de gestionnaires impaires. Le bruit ne
satisfait pas ces quatre conditions a la fois. Cela tourne a vingt six millions
de candidats par seconde sur huit fils.

Rien de la cle n'est ecrit dans le logiciel ni dans ce depot. C'est votre dump
qui rend la sienne, et une cle trouvee ainsi est rangee a cote de ce dump la,
donc un autre dump avec une autre cle ne l'ecrase jamais.

</details>

**Pourquoi c'est fait ainsi.** Tamagotchi Paradise est un produit toujours en
vente, pas une console abandonnee. Rien ici ne remplace son achat, et rien ici
ne permet d'y jouer sans elle : il faut posseder physiquement un boitier,
l'ouvrir, et lire sa propre memoire. Ce que Capybara vous rend, c'est ce que
vous avez deja paye, sur un ecran qui ne tient pas sur une pile bouton. C'est
la ligne honnete, et le projet s'y tient meme quand elle rend le logiciel plus
difficile a prendre en main.

Sans dump, l'application s'ouvre et vous en demande un.

### Premiers pas

1. Prenez un executable dans les
   [releases](https://github.com/infinition/capybara/releases), ou compilez le.
2. Ouvrez Capybara et chargez votre dump. Il est recopie dans le dossier de
   donnees : il reste trouvable meme si vous deplacez l'original.
3. Laissez la jauge finir si votre dump est chiffre. Rien a faire : la
   recherche part toute seule et la console demarre a la fin. Si vous connaissez
   deja votre cle, collez la dans le champ pour eviter l'attente.
4. Jouez. La console reprend sa derniere partie toute seule a l'ouverture
   suivante, comme un vrai boitier qu'on rallume.

L'onglet **Aide** integre explique le reste, en francais et en anglais.

### Ce qu'il sait faire

**Jouer.** A ou Fleche gauche, B ou Espace, C ou Fleche droite, Fleche haut et
Fleche bas tournent la molette. Les touches tenues se combinent, c'est ainsi
qu'on ranime un personnage. Chaque touche et chaque bouton de la souris se
remappent, et le reglage est retenu.

Le mode jeu retire le cadre de la fenetre et laisse la console seule sur le
bureau, decoupee a sa forme. Elle se deplace ou l'on veut, se maintient au
dessus des autres fenetres, et un clic droit dessus ouvre tout sans repasser par
le panneau.

<div align="center">
<img src="assets/screenshots/game-mode.png" alt="Mode jeu : la console seule sur le bureau" width="360">
</div>

> **Si un carre noir entoure la console.** Decouper la coque sur le bureau
> demande une transparence par pixel, et sous Windows c'est le pilote graphique
> qui en decide, pas le programme. Certaines cartes n'offrent tout simplement
> pas de surface capable de porter une couche alpha, et aucune demande d'une
> application ne les fera changer d'avis. Le meme binaire est donc decoupe sur
> une machine et enferme dans du noir sur la suivante.
>
> Si la votre est de celles la, ouvrez **Personnalisation** et cochez **Decouper
> la fenetre a la forme de la coque**. Windows clippe alors la fenetre lui meme
> et ne consulte jamais la carte graphique, ce qui marche partout.
>
> C'est un contournement, pas une reparation, et cela se voit : la decoupe est
> du tout ou rien par pixel, donc le contour devient net et legerement dentele
> au lieu d'etre fondu. C'est tout le prix a payer, et il ne se paie que sur les
> machines qui en ont besoin.
>
> macOS compose la transparence sans faute et n'a besoin de rien de tout cela.
> Sous Linux cela depend de votre compositeur ; sans lui, decochez le fond
> transparent dans le meme panneau et la fenetre redevient ordinaire.

**Sauvegardes.** Un emplacement est une partie : le personnage, son age, ses
jauges, son journal. Chaque dump garde les siens. Une nouvelle partie demande
un nom et laisse la precedente intacte sur le disque. Un emplacement s'efface,
avec ses points de reprise, apres confirmation.

**Points de reprise.** A ne pas confondre avec une sauvegarde. Un point fige
toute la machine, coeur et peripheriques compris, et permet de revenir en
arriere a la seconde pres. Un point est pris chaque minute et garde douze
heures. Ils s'exportent et s'importent en fichiers.

<div align="center">
<img src="assets/screenshots/recovery-points.png" alt="Menu du clic droit listant les points de reprise par heure" width="560">
</div>

<p align="center"><i>Clic droit sur la console, puis une heure. Douze heures de partie, minute par minute.</i></p>

**Habillage.** La coque accepte vos images : fond, papier de la fenetre,
calotte, et un masque de decoupe qui remplace la silhouette de la console. Les
couleurs, l'opacite, le mot imprime, le relief, les ombres, la rotation du
calque, la taille de l'ecran, celle des boutons et leur ecartement se reglent,
console par console. Rien n'est global : chaque console garde son allure.

<div align="center">
<img src="assets/screenshots/appearance-paper.png" alt="Onglet Personnalisation, avec une photo posee en papier de fenetre" width="880">
</div>

<p align="center"><i>Chaque curseur se voit sur la coque pendant qu'on le tire. Ici une photo glissee sous la fenetre transparente.</i></p>

Le meme onglet porte les commandes : quelles touches tiennent quel bouton, et ce
que font les trois boutons de la souris quand on clique sur l'ecran au lieu de
viser les petites pastilles.

<div align="center">
<img src="assets/screenshots/appearance-controls.png" alt="Onglet Personnalisation, commandes et geometrie des boutons" width="880">
</div>

**Le masque** merite un mot. C'est une image en noir et blanc qui decide de la
forme du papier : le noir le laisse voir, le blanc le cache, et ce qui tombe
hors de l'image est cache aussi. Chargez cette etoile comme masque et le papier
apparait en etoile, quelle que soit la silhouette de la console.

<div align="center">
<img src="assets/screenshots/mask-example.png" alt="Une etoile noire sur fond blanc, utilisee comme masque de decoupe" width="150">
</div>

**Liaison serie.** La console parle par un UART a 460800 bauds, le port par
lequel un vrai boitier recoit des objets ou joue a deux. Le controleur est
modelise et un pont bidirectionnel vers l'hote est en place.

> **Pour l'instant la liaison reclame un intermediaire.** Deux programmes ne
> peuvent pas ouvrir le meme port COM, et Capybara n'a pas de fil. Il faut donc
> un logiciel d'appairage de ports serie virtuels, comme Virtual Serial Port
> Driver ou com0com. C'est une contrainte provisoire : un transport interne, qui
> ne demande aucun pilote, est la prochaine etape.

Il cree deux ports COM relies dos a dos :
Capybara ouvre un bout, l'outil de transfert ouvre l'autre. Les deux cotes
utilisent 460800 bauds, 8 bits de donnees, aucune parite, 1 bit d'arret, et un
meme port ne s'ouvre pas deux fois. Appairee ainsi, un outil de transfert parle
a votre console comme si elle etait branchee.

<div align="center">
<img src="assets/screenshots/uart-connecting.png" alt="La console en train d'etablir la liaison serie" width="300">
&nbsp;&nbsp;
<img src="assets/screenshots/uart-item-received.png" alt="La console debloquant un objet recu par la liaison" width="380">
</div>

<p align="center"><i>La console demande la liaison, puis debloque ce qui est arrive. Ce baobab a ete envoye depuis l'ordinateur.</i></p>

**Vue navigateur.** Un serveur local publie l'ecran et accepte les commandes :
la console se regarde et se joue depuis un telephone sur le meme reseau.

### Ou vont vos fichiers

Tout vit dans le dossier de donnees du systeme, jamais a cote de l'executable :
un programme que vous deplacez garde ses parties, et un dossier en lecture
seule ne bloque rien.

| Systeme | Dossier |
|---|---|
| Windows | `%APPDATA%\Capybara\data` |
| macOS | `~/Library/Application Support/Capybara` |
| Linux | `~/.local/share/capybara` |

On y trouve les dumps importes, les sauvegardes, les points de reprise et les
captures de la liaison. Un dossier reste d'un ancien nom y est deplace une fois,
tout seul.

### Etat

| Domaine | Etat |
|---|---|
| Coeur ARMv7-M, Thumb-2 | Execute le firmware d'usine plus vite que le temps reel |
| Ecran, 128 x 128 RGB565 | Complet |
| Boutons, molette, veille profonde et reveil materiel | Complet |
| Horloge temps reel, calendrier, vieillissement | Complet |
| Sauvegardes persistantes et points de reprise | Complet |
| Son | Complet |
| Lien serie, page `0x4000B000` | UART1 modelise, pont hote a 460800 bauds, demande un logiciel d'appairage de ports |
| Editions | Toutes les editions de Tamagotchi Paradise testees (Land, Water, Sky, Jade Forest, White Glacier et Orange Tropical) |
| My Lab | Teste : demarre et se joue dans sa propre coque paysage. Sa carte SD est en lecture seule, servie depuis un dossier local |

Si vous rencontrez un bug ou un comportement inattendu sur n'importe quelle edition, signalez-le dans les [issues GitHub](https://github.com/infinition/capybara/issues).

### Compiler

```
cargo build --release
```

Le binaire arrive dans `target/release/capybara`.

### Pour contribuer

Quarante-neuf sondes vivent dans `examples/`, toutes en `<dump.bin> <cle hex>`.
Ce sont les instruments avec lesquels la retro-ingenierie a ete faite. Elles
restent dans le depot parce que le travail n'est pas fini.

- `boot_probe`, la generaliste : zones parcourues, adresses les plus executees,
  registres touches avec le compteur de programme qui les touche.
- `mmio_releve_probe`, une ligne par registre materiel, faite pour etre passee a
  `diff` entre deux executions. C'est elle qui a trouve le port serie.
- `table_scenes_probe`, extrait la table des scenes de n'importe quelle edition
  sans rien executer. Les numeros de scene different d'une edition a l'autre :
  ne jamais en recopier un.
- `watch_probe`, s'arrete a la Nieme visite d'une adresse ou a la Nieme
  modification d'un mot, et rend la pile d'appels reelle.
- `veille_probe`, reconstruit l'etat de veille et rejoue un reveil, sans
  attendre le delai d'inactivite.

Les tests qui reclament un dump lisent deux variables d'environnement, et se
sautent proprement sans elles :

```
export SONIX_DEVICE_KEY=0x........
export SONIX_DUMPS=<dossier contenant les .bin>
```

Tout ce sur quoi l'emulateur repose a ete mesure sur le materiel, pas suppose :
le brochage, la vraie carte memoire, le format des load tables Sonix, la
derivation de cle AES, et les seize defauts de decodage ARMv7-M trouves en
faisant tourner du vrai code.

### Soutenir

Si ce travail vous est utile :

<a href="https://www.buymeacoffee.com/infinition"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-infinition-yellow" alt="Buy me a coffee"></a>

### Mentions legales

Capybara est un travail independant de retro-ingenierie a des fins
d'interoperabilite. Il n'est ni affilie, ni approuve, ni lie a Bandai.
Tamagotchi et Tamagotchi Paradise sont des marques de Bandai. Aucun firmware,
aucune ROM, aucune cle et aucun element graphique ou sonore de la console n'est
contenu dans ce depot ni dans les executables publies. Tout ce dont il a besoin
se lit sur un appareil dont vous etes proprietaire.

Distribue sous licence GNU General Public License v3.0. Voir [LICENSE](LICENSE).
