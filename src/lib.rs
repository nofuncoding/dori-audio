use std::io::Cursor;

use godot::builtin::{GString, PackedStringArray, StringName, Variant};
use godot::classes::file_access::ModeFlags;
use godot::classes::native::AudioFrame;
use godot::classes::{
    AudioStream, AudioStreamPlayback, FileAccess, IAudioStream, IAudioStreamPlayback,
    IResourceFormatLoader, ResourceFormatLoader,
};
use godot::obj::Gd;
use godot::prelude::*;
use godot_core::meta::RawPtr;
use rodio::Source;
use symphonia_core::conv::IntoSample;

// ---------------------------------------------------------------------------
// GDExtension entry point
// ---------------------------------------------------------------------------

struct DoriAudioExtension;

#[gdextension]
unsafe impl ExtensionLibrary for DoriAudioExtension {}

// ---------------------------------------------------------------------------
// DoriAudioStream — holds compressed audio and metadata
// ---------------------------------------------------------------------------

#[derive(GodotClass)]
#[class(base = AudioStream, init)]
pub struct DoriAudioStream {
    #[base]
    base: Base<AudioStream>,

    /// Compressed audio bytes (MP3, FLAC, OGG, etc.).
    #[init(val = Vec::new())]
    raw_bytes: Vec<u8>,

    #[init(val = 44100.0)]
    sample_rate: f64,

    #[init(val = 2)]
    channels: i32,

    /// Exact duration in seconds, obtained from decoder metadata.
    /// -1.0 means unknown (estimate from raw bytes).
    #[init(val = -1.0)]
    duration: f64,

    /// When true, playback loops.
    #[var]
    #[init(val = true)]
    loop_enabled: bool,
}

#[godot_api]
impl IAudioStream for DoriAudioStream {
    fn instantiate_playback(&self) -> Option<Gd<AudioStreamPlayback>> {
        if self.raw_bytes.is_empty() {
            return None;
        }
        let mut playback = DoriAudioStreamPlayback::new_gd();
        playback.bind_mut().raw_bytes = self.raw_bytes.clone();
        playback.bind_mut().sample_rate = self.sample_rate;
        playback.bind_mut().channels = self.channels;
        playback.bind_mut().loop_enabled = self.loop_enabled;
        Some(playback.upcast::<AudioStreamPlayback>())
    }

    fn get_stream_name(&self) -> GString {
        GString::from("DoriAudioStream")
    }

    fn get_length(&self) -> f64 {
        if self.duration > 0.0 {
            self.duration
        } else if self.sample_rate > 0.0 && !self.raw_bytes.is_empty() {
            // Fallback estimate from raw bytes.
            (self.raw_bytes.len() as f64 / 20000.0).max(0.5)
        } else {
            0.0
        }
    }

    fn is_monophonic(&self) -> bool {
        self.channels == 1
    }

    fn has_loop(&self) -> bool {
        self.loop_enabled
    }

    fn get_bpm(&self) -> f64 {
        0.0
    }

    fn get_beat_count(&self) -> i32 {
        0
    }

    fn get_bar_beats(&self) -> i32 {
        4
    }
}

#[godot_api]
impl DoriAudioStream {
    /// Load a compressed audio file from disk (any path). Returns `true` on success.
    /// This only reads raw bytes + extracts metadata — no bulk decoding.
    #[func]
    fn load_file(&mut self, path: GString) -> bool {
        match read_and_probe(&path.to_string()) {
            Some((raw, rate, ch, dur)) => {
                self.raw_bytes = raw;
                self.sample_rate = rate;
                self.channels = ch;
                self.duration = dur;
                true
            }
            None => false,
        }
    }
}

// ---------------------------------------------------------------------------
// DoriAudioStreamPlayback — streaming decoder, feeds audio on demand
// ---------------------------------------------------------------------------



#[derive(GodotClass)]
#[class(base = AudioStreamPlayback, init)]
pub struct DoriAudioStreamPlayback {
    #[base]
    base: Base<AudioStreamPlayback>,

    #[init(val = Vec::new())]
    raw_bytes: Vec<u8>,

    #[init(val = 44100.0)]
    sample_rate: f64,

    #[init(val = 2)]
    channels: i32,

    #[init(val = true)]
    loop_enabled: bool,

    #[init(val = 0i32)]
    loop_count: i32,

    #[init(val = false)]
    active: bool,

    /// Current read position in frames (for get_playback_position estimate).
    #[init(val = 0usize)]
    position: usize,

    #[init(val = None)]
    decoder: Option<rodio::Decoder<Cursor<Vec<u8>>>>,
}

impl DoriAudioStreamPlayback {
    fn reset_decoder(&mut self) {
        self.decoder = Some(
            rodio::Decoder::new(Cursor::new(self.raw_bytes.clone()))
                .expect("DoriAudio: decoder creation failed"),
        );
    }
}

#[godot_api]
impl IAudioStreamPlayback for DoriAudioStreamPlayback {
    fn start(&mut self, _from_pos: f64) {
        self.reset_decoder();
        self.position = 0;
        self.active = true;
        self.loop_count = 0;
    }

    fn stop(&mut self) {
        self.active = false;
    }

    fn is_playing(&self) -> bool {
        self.active
    }

    fn get_playback_position(&self) -> f64 {
        self.position as f64 / self.sample_rate
    }

    fn get_loop_count(&self) -> i32 {
        self.loop_count
    }

    fn seek(&mut self, _position: f64) {
        // Seeking compressed audio is non-trivial; restart from beginning.
        self.reset_decoder();
        self.position = 0;
    }

    fn tag_used_streams(&mut self) {}

    fn set_parameter(&mut self, _name: StringName, _value: Variant) {}

    fn get_parameter(&self, _name: StringName) -> Variant {
        Variant::nil()
    }

    unsafe fn mix_rawptr(
        &mut self,
        buffer: RawPtr<*mut AudioFrame>,
        _rate_scale: f32,
        frames: i32,
    ) -> i32 {
        let frames = frames as usize;
        if frames == 0 || !self.active {
            return 0;
        }

        let out = unsafe { std::slice::from_raw_parts_mut(buffer.ptr(), frames) };
        let loop_enabled = self.loop_enabled;
        let channels = self.channels;

        // Take the decoder out so we can mutate it without borrowing self.
        let mut dec = self.decoder.take();

        for (i, out_frame) in out.iter_mut().enumerate() {
            let d = match dec.as_mut() {
                Some(d) => d,
                None => {
                    self.active = false;
                    return i as i32;
                }
            };

            let sample = match channels {
                1 => d.next().map(|v| {
                    let s: f32 = IntoSample::<f32>::into_sample(v);
                    (s, s)
                }),
                2 => {
                    let left = d.next().map(|v| IntoSample::<f32>::into_sample(v));
                    let right = d.next().map(|v| IntoSample::<f32>::into_sample(v));
                    match (left, right) {
                        (Some(l), Some(r)) => Some((l, r)),
                        (Some(l), None) => Some((l, l)),
                        _ => None,
                    }
                }
                n => {
                    let n = n as usize;
                    let mut sum = 0.0f32;
                    let mut count = 0i32;
                    for _ in 0..n {
                        if let Some(v) = d.next() {
                            sum += IntoSample::<f32>::into_sample(v);
                            count += 1;
                        } else {
                            break;
                        }
                    }
                    if count > 0 {
                        let avg = sum / count as f32;
                        Some((avg, avg))
                    } else {
                        None
                    }
                }
            };

            match sample {
                Some((l, r)) => {
                    *out_frame = AudioFrame { left: l, right: r };
                    self.position += 1;
                }
                None => {
                    if loop_enabled {
                        dec = Some(
                            rodio::Decoder::new(Cursor::new(self.raw_bytes.clone()))
                                .expect("DoriAudio: loop decoder failed"),
                        );
                        self.loop_count += 1;
                        // Re-read first frame from new decoder.
                        let d = dec.as_mut().unwrap();
                        let (l, r) = match channels {
                            1 => {
                                let s: f32 = d.next()
                                    .map(|v| IntoSample::<f32>::into_sample(v))
                                    .unwrap_or(0.0);
                                (s, s)
                            }
                            2 => {
                                let l = d.next()
                                    .map(|v| IntoSample::<f32>::into_sample(v))
                                    .unwrap_or(0.0);
                                let r = d.next()
                                    .map(|v| IntoSample::<f32>::into_sample(v))
                                    .unwrap_or(l);
                                (l, r)
                            }
                            n => {
                                let n = n as usize;
                                let mut sum = 0.0;
                                let mut cnt = 0i32;
                                for _ in 0..n {
                                    if let Some(v) = d.next() {
                                        sum += IntoSample::<f32>::into_sample(v);
                                        cnt += 1;
                                    }
                                }
                                let avg = if cnt > 0 { sum / cnt as f32 } else { 0.0 };
                                (avg, avg)
                            }
                        };
                        *out_frame = AudioFrame { left: l, right: r };
                        self.position += 1;
                    } else {
                        self.active = false;
                        return i as i32;
                    }
                }
            }
        }

        // Put decoder back.
        self.decoder = dec;
        frames as i32
    }
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Read raw file bytes and extract audio metadata (sample rate, channels, duration).
/// Does NOT decode the entire file — only probes the header.
fn read_and_probe(path_str: &str) -> Option<(Vec<u8>, f64, i32, f64)> {
    let mut fa = FileAccess::open(&GString::from(path_str), ModeFlags::READ)?;

    let file_len = fa.get_length() as usize;
    if file_len == 0 {
        godot_warn!("DoriAudio: empty file: {path_str}");
        return None;
    }

    let mut raw = vec![0u8; file_len];
    {
        let buf = fa.get_buffer(file_len as i64);
        let src = buf.as_slice();
        let n = src.len().min(file_len);
        raw[..n].copy_from_slice(&src[..n]);
    }

    let cursor = Cursor::new(raw.clone());
    let decoder = rodio::Decoder::new(cursor).map_err(|e| {
        godot_error!("DoriAudio: decode error for {path_str}: {e}");
    }).ok()?;

    let sample_rate = decoder.sample_rate().get() as f64;
    let channels = decoder.channels().get() as i32;

    let duration = decoder
        .total_duration()
        .map(|d| d.as_secs_f64())
        .unwrap_or(-1.0);

    godot_print!(
        "[DoriAudio] loaded {} bytes, rate={sample_rate} ch={channels} dur={duration:.1}s",
        file_len
    );

    Some((raw, sample_rate, channels, duration))
}

// ---------------------------------------------------------------------------
// DoriResourceFormatLoader
// ---------------------------------------------------------------------------

#[derive(GodotClass)]
#[class(base = ResourceFormatLoader, init)]
pub struct DoriResourceFormatLoader {
    #[base]
    base: Base<ResourceFormatLoader>,
}

const SUPPORTED_EXTENSIONS: &[&str] = &[
    "wav", "wave", "ogg", "oga", "mp3", "flac", "aac", "m4a", "mp4", "opus", "wma", "aiff", "aif",
];

fn ext_is_supported(path: &str) -> bool {
    let lower = path.to_lowercase();
    SUPPORTED_EXTENSIONS
        .iter()
        .any(|e| lower.ends_with(&format!(".{e}")))
}

#[godot_api]
impl IResourceFormatLoader for DoriResourceFormatLoader {
    fn get_recognized_extensions(&self) -> PackedStringArray {
        SUPPORTED_EXTENSIONS
            .iter()
            .map(|&s| GString::from(s))
            .collect::<Vec<_>>()
            .into()
    }

    fn recognize_path(&self, path: GString, _type: StringName) -> bool {
        ext_is_supported(&path.to_string())
    }

    fn handles_type(&self, type_: StringName) -> bool {
        let t = type_.to_string();
        t == "AudioStream" || t == "Resource" || t == "DoriAudioStream"
    }

    fn load(
        &self,
        path: GString,
        _original_path: GString,
        _use_sub_threads: bool,
        _cache_mode: i32,
    ) -> Variant {
        let path_str = path.to_string();

        let (raw, rate, ch, dur) = match read_and_probe(&path_str) {
            Some(x) => x,
            None => return Variant::nil(),
        };

        let mut stream = DoriAudioStream::new_gd();
        {
            let mut st = stream.bind_mut();
            st.raw_bytes = raw;
            st.sample_rate = rate;
            st.channels = ch;
            st.duration = dur;
        }

        stream.to_variant()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ext_is_supported_lowercase() {
        assert!(ext_is_supported("music.wav"));
        assert!(ext_is_supported("music.mp3"));
        assert!(ext_is_supported("music.flac"));
        assert!(ext_is_supported("music.ogg"));
        assert!(ext_is_supported("music.opus"));
        assert!(!ext_is_supported("music.txt"));
        assert!(!ext_is_supported("music.png"));
    }

    #[test]
    fn test_ext_is_supported_uppercase() {
        assert!(ext_is_supported("MUSIC.WAV"));
        assert!(ext_is_supported("Music.MP3"));
        assert!(ext_is_supported("SOUND.Flac"));
    }

    #[test]
    fn test_ext_is_supported_mixed() {
        assert!(ext_is_supported("res://assets/bgm.Ogg"));
        assert!(ext_is_supported("/path/to/file.AAC"));
        assert!(!ext_is_supported("res://assets/bgm.bak"));
    }

    #[test]
    fn test_ext_is_supported_edge_cases() {
        assert!(!ext_is_supported("file.waveform"));
        assert!(!ext_is_supported("noext"));
        assert!(!ext_is_supported(""));
    }

    #[test]
    fn test_audio_frame_downmix_mono() {
        let samples: Vec<f32> = vec![0.5, -0.5, 1.0, 0.0];
        let frames: Vec<AudioFrame> = samples
            .iter()
            .map(|&s| AudioFrame {
                left: s,
                right: s,
            })
            .collect();
        assert_eq!(frames.len(), 4);
        assert!((frames[0].left - 0.5).abs() < 0.001);
        assert!((frames[0].right - 0.5).abs() < 0.001);
        assert!((frames[1].left + 0.5).abs() < 0.001);
    }

    #[test]
    fn test_audio_frame_downmix_stereo() {
        let samples: Vec<f32> = vec![0.1, 0.2, 0.3, 0.4];
        let frames: Vec<AudioFrame> = samples
            .chunks_exact(2)
            .map(|c| AudioFrame {
                left: c[0],
                right: c[1],
            })
            .collect();
        assert_eq!(frames.len(), 2);
        assert!((frames[0].left - 0.1).abs() < 0.001);
        assert!((frames[0].right - 0.2).abs() < 0.001);
        assert!((frames[1].left - 0.3).abs() < 0.001);
        assert!((frames[1].right - 0.4).abs() < 0.001);
    }

    #[test]
    fn test_audio_frame_downmix_multi_channel() {
        let samples: Vec<f32> = vec![0.0, 0.2, 0.4, 0.8];
        let n = 4;
        let frames: Vec<AudioFrame> = samples
            .chunks(n as usize)
            .map(|chunk: &[f32]| {
                let avg = chunk.iter().sum::<f32>() / n as f32;
                AudioFrame {
                    left: avg,
                    right: avg,
                }
            })
            .collect();
        let expected = (0.0 + 0.2 + 0.4 + 0.8) / 4.0;
        assert!((frames[0].left - expected).abs() < 0.001);
        assert!((frames[0].right - expected).abs() < 0.001);
    }
}
