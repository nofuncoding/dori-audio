# Dori Audio

Godot 4.6 GDExtension 音频格式插件，基于 [godot-rust](https://github.com/godot-rust/gdext) 和 [rodio](https://github.com/RustAudio/rodio)/symphonia。

支持 WAV、OGG/Vorbis、MP3、FLAC、AAC、M4A、Opus、WMA、AIFF 等格式的原生解码与播放，无需 Godot 内置导入管线。

## 依赖

- Rust 1.80+ (nightly 或 stable)
- Godot 4.6+
- 构建工具: `cargo`

## 构建

```bash
cd dori-audio
cargo build --release
```

生成文件：
- `target/release/libdori_audio.so` (Linux)
- `target/release/dori_audio.dll` (Windows)
- `target/release/libdori_audio.dylib` (macOS)

## 测试

```bash
cargo test
```

测例覆盖：扩展名识别（大小写、边界条件）、AudioFrame 声道下混（单声道/立体声/多声道）。

## 示例项目

`demo/` 目录包含一个完整的 Godot 4.6 项目，展示 DoriAudioStream 的使用。

```bash
cd demo
# 先确保已构建扩展：cargo build --release（在仓库根目录）
godot --editor .
```

运行后使用 **Load Audio File…** 按钮选择任意支持的音频文件，即可播放。

详见 [`demo/README.md`](demo/README.md)。

## 在 Godot 中使用

### 1. 配置 `.gdextension`

将仓库根目录的 `dori-audio.gdextension` 复制到你的 Godot 项目根目录。

或者在你的 Godot 项目根目录创建符号链接：

```bash
ln -s ../dori-audio/dori-audio.gdextension .
```

`.gdextension` 中的库路径默认为 `res://../target/...`，假设 Godot 项目和 `dori-audio` 仓库同级。如果目录结构不同，请编辑路径。

### 2. 拖入音频文件

启动 Godot 编辑器，将任意支持的音频文件拖入文件系统面板。

`DoriResourceFormatLoader` 会自动识别扩展名，将文件加载为 `DoriAudioStream` 资源。

### 3. 脚本使用

```gdscript
# 在脚本中直接创建
var stream = DoriAudioStream.new()

# 通过 ResourceLoader 加载
var stream = load("res://music.mp3")

# 播放
var player = AudioStreamPlayer.new()
player.stream = stream
add_child(player)
player.play()
```

### 4. 加载器支持的扩展名

| 格式 | 扩展名 |
|------|--------|
| WAV | `.wav`, `.wave` |
| OGG Vorbis | `.ogg`, `.oga` |
| MP3 | `.mp3` |
| FLAC | `.flac` |
| AAC | `.aac` |
| MP4/M4A | `.m4a`, `.mp4` |
| Opus | `.opus` |
| WMA | `.wma` |
| AIFF | `.aiff`, `.aif` |

## 架构

```
DoriResourceFormatLoader  →  读取原始文件
         │
         ▼
    rodio::Decoder (symphonia)
         │
         ▼  PCM f32 samples → 立体声 AudioFrame
         │
    DoriAudioStream  (AudioStream 子类)
    持有预解码的 Vec<AudioFrame>
         │
         ▼  instantiate_playback()
    DoriAudioStreamPlayback  (AudioStreamPlayback 子类)
         │
         ▼  mix_rawptr() - 线性插值 + 变速
    Godot AudioServer
```

## API 参考

### DoriAudioStream

继承 `AudioStream`。

| 方法 | 返回 | 说明 |
|------|------|------|
| `instantiate_playback()` | `AudioStreamPlayback?` | 创建播放实例 |
| `get_stream_name()` | `String` | 返回 `"DoriAudioStream"` |
| `get_length()` | `float` | 时长（秒） |
| `is_monophonic()` | `bool` | 是否单声道 |
| `loop_enabled` | `bool` | 是否循环播放（可在 Inspector 中切换，默认开启） |
| `has_loop()` | `bool` | 返回 `loop_enabled` 的值 |
| `load_file(path)` | `bool` | 从任意路径加载音频文件（支持 res://、user://、绝对路径），成功返回 `true` |

### DoriAudioStreamPlayback

继承 `AudioStreamPlayback`。

| 方法 | 说明 |
|------|------|
| `start(from_position)` | 从指定位置开始播放 |
| `stop()` | 停止播放 |
| `is_playing()` | 是否正在播放 |
| `get_playback_position()` | 当前播放位置（秒） |
| `seek(position)` | 跳转到指定位置 |
| `mix_rawptr(buffer, rate_scale, frames)` | 音频混合回调（支持变速） |

### DoriResourceFormatLoader

继承 `ResourceFormatLoader`。

| 方法 | 说明 |
|------|------|
| `get_recognized_extensions()` | 返回支持的扩展名列表 |
| `recognize_path(path, type)` | 检测路径是否为支持的格式 |
| `handles_type(type)` | 检测是否处理指定资源类型 |
| `load(path, ...)` | 加载并解码音频文件 |

## 当前限制

- **Seek 精度**: 跳转时从头重新创建 decoder（MP3 帧精确定位需额外索引）。
- **多声道**: 超过 2 声道的源会下混为立体声。

## 许可证

MIT — 详见 [LICENSE](LICENSE)
