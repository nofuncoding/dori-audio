# Dori Audio — Demo Project

This is a minimal Godot 4.6 project demonstrating the `dori-audio` GDExtension.

## Prerequisites

- Godot 4.6+
- `libdori_audio.so` (or your platform's equivalent) built from the parent directory

## Setup

```bash
# 1. Build the extension (from repo root)
cd ..
cargo build --release

# 2. Open this folder in Godot
godot --editor .
```

## What it does

- Shows a centered UI with **Load**, **Play**, **Stop** buttons
- The **Load** button opens a file dialog filtered to supported audio formats
- Selecting a file triggers `DoriResourceFormatLoader::load()`, which decodes it via rodio/symphonia
- The decoded `DoriAudioStream` is assigned to an `AudioStreamPlayer` and can be played/stopped

## Controls

| Button | Action |
|---|---|
| **Load Audio File…** | Opens file dialog; pick WAV, MP3, FLAC, OGG, AAC, M4A, Opus etc. |
| **Play** | Starts/resumes playback |
| **Stop** | Stops playback |

## Project structure

```
demo/
├── project.godot              # Godot project config
├── dori-audio.gdextension     # Extension entry (copy of ../dori-audio.gdextension)
├── demo_player.gd             # Demo script
└── main.tscn                  # Default scene
```
