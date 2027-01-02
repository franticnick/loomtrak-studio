//! Decode WAV, MP3 (MPEG Layer III) and FLAC files into tracker samples.
//!
//! WAV uses the local RIFF parser; MP3 uses `sori-mp3-dec` and FLAC uses
//! `claxon`, both pure Rust and MIT/Apache-2.0 licensed.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::error::{format_err, Result};
use crate::model::Sample;
use crate::wav;

/// Maximum frames decoded from a single MP3/FLAC import (10 minutes at 48 kHz).
/// Prevents constant-subframe FLAC bombs or huge files from allocating
/// unbounded PCM buffers.
pub const MAX_AUDIO_DECODE_FRAMES: u64 = 28_800_000;
/// Maximum interleaved f32 values decoded from a single MP3/FLAC import.
pub const MAX_AUDIO_DECODE_FLOATS: usize = (MAX_AUDIO_DECODE_FRAMES as usize) * 2;

#[derive(Clone, Debug)]
pub struct AudioData {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    /// Mono frames, or interleaved `[L, R, ...]` stereo frames for
    /// `channels == 2`, normalized to [-1.0, 1.0].
    pub samples: Vec<f32>,
}

/// True when `path` has a supported audio-file extension (WAV, MP3 or FLAC).
pub fn is_supported_audio_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        e.eq_ignore_ascii_case("wav")
            || e.eq_ignore_ascii_case("wave")
            || e.eq_ignore_ascii_case("mp3")
            || e.eq_ignore_ascii_case("flac")
    })
}

/// Decode a supported audio file (WAV, MP3 or FLAC) to mono normalized audio.
pub fn load_audio_file(path: &Path) -> Result<AudioData> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "wav" | "wave" => {
            let wav = wav::load_wav_file(path)?;
            Ok(AudioData {
                sample_rate: wav.sample_rate,
                channels: wav.channels,
                bits_per_sample: wav.bits_per_sample,
                samples: wav.samples,
            })
        }
        "mp3" => load_mp3_file(path),
        "flac" => load_flac_file(path),
        _ => format_err("unsupported audio file (expected WAV, MP3 or FLAC)"),
    }
}

/// Convert decoded audio into a tracker sample. Stereo audio stays interleaved
/// stereo. The sample keeps its original pitch: its sample rate is folded into
/// the relative note and finetune.
pub fn audio_to_sample(audio: &AudioData, name: &str) -> Sample {
    if audio.channels == 2 {
        wav::sample_from_interleaved_stereo_rate(&audio.samples, name, Some(audio.sample_rate))
    } else {
        wav::sample_from_f32_rate(&audio.samples, name, Some(audio.sample_rate))
    }
}

/// Length in bytes of an ID3v2 tag at the start of `data` (0 when absent).
pub fn id3v2_len(data: &[u8]) -> usize {
    if data.len() < 10 || !data.starts_with(b"ID3") {
        return 0;
    }
    // Validate major version (2..=4), revision != 0xFF, and synchsafe size MSBs.
    if !(2..=4).contains(&data[3]) || data[4] == 0xFF || data[6..10].iter().any(|&b| b & 0x80 != 0)
    {
        return 0;
    }
    let size = data[6..10]
        .iter()
        .fold(0usize, |v, &b| (v << 7) | usize::from(b));
    let footer = if data[5] & 0x10 != 0 { 10 } else { 0 };
    10usize.saturating_add(size).saturating_add(footer)
}

fn load_mp3_file(path: &Path) -> Result<AudioData> {
    use sori_mp3_dec::{Decoder, DecoderOptions, Event};

    let mut file = File::open(path)?;
    let mut decoder = Decoder::new(DecoderOptions::default());
    let mut out = Vec::new();
    let mut sample_rate = 0u32;
    let mut channels = 0u16;
    let mut buf = vec![0u8; 64 * 1024];
    let mut finished = false;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            if finished {
                break;
            }
            decoder.finish();
            finished = true;
        } else if decoder.push(&buf[..n]).is_err() {
            return format_err("MP3 decoder rejected input");
        }
        while let Some(event) = decoder.next_event() {
            match event {
                Event::Format(fmt) => {
                    if !(1..=2).contains(&fmt.channels) {
                        return format_err(format!(
                            "unsupported MP3 channel count {} (mono/stereo only)",
                            fmt.channels
                        ));
                    }
                    sample_rate = fmt.sample_rate;
                    channels = u16::from(fmt.channels);
                }
                Event::Pcm(audio) => {
                    let ch = usize::from(audio.channels);
                    if ch == 0 || ch > 2 {
                        return format_err(format!(
                            "unsupported MP3 channel count {ch} (mono/stereo only)"
                        ));
                    }
                    if channels == 0 {
                        channels = audio.channels as u16;
                    } else if channels != audio.channels as u16 {
                        return format_err("MP3 channel count changed mid-stream");
                    }
                    if out.len().saturating_add(audio.pcm.len()) > MAX_AUDIO_DECODE_FLOATS {
                        return format_err(
                            "MP3 audio exceeds the maximum import length (10 minutes at 48 kHz)",
                        );
                    }
                    for frame in audio.pcm.chunks_exact(ch) {
                        for &s in frame {
                            out.push(if s.is_finite() {
                                s.clamp(-1.0, 1.0)
                            } else {
                                0.0
                            });
                        }
                    }
                }
                Event::Tag(_) | Event::End { .. } => {}
            }
        }
        if n == 0 {
            break;
        }
    }
    if out.is_empty() || sample_rate == 0 || channels == 0 {
        return format_err("MP3 contains no decodable Layer III audio");
    }
    Ok(AudioData {
        sample_rate,
        channels,
        bits_per_sample: 16,
        samples: out,
    })
}

/// Skip an optional ID3v2 tag before the FLAC stream and return the offset.
fn skip_flac_id3(file: &mut File) -> Result<u64> {
    let mut head = [0u8; 10];
    let mut got = 0usize;
    while got < head.len() {
        let n = file.read(&mut head[got..])?;
        if n == 0 {
            break;
        }
        got += n;
    }
    let skip = if got == head.len() && &head[..3] == b"ID3" {
        id3v2_len(&head) as u64
    } else {
        0
    };
    if skip > 0 {
        file.seek(SeekFrom::Start(skip))?;
    } else {
        file.seek(SeekFrom::Start(0))?;
    }
    Ok(skip)
}

fn flac_result<T>(result: std::result::Result<T, claxon::Error>) -> Result<T> {
    result.map_err(|e| crate::error::Ft2Error::Format(format!("FLAC decode error: {e}")))
}

fn decode_flac_samples<R: std::io::Read>(
    reader: &mut claxon::FlacReader<R>,
    scale: f32,
    max_floats: usize,
) -> Result<Vec<f32>> {
    let mut out = Vec::new();
    // `.take(max_floats + 1)` bounds work and memory even for constant
    // subframes that expand tiny blocks into thousands of samples.
    for sample in reader.samples().take(max_floats.saturating_add(1)) {
        let v = (flac_result(sample)? as f32 * scale).clamp(-1.0, 1.0);
        out.push(v);
    }
    if out.len() > max_floats {
        return format_err("FLAC audio exceeds the maximum import length (10 minutes at 48 kHz)");
    }
    Ok(out)
}

fn load_flac_file(path: &Path) -> Result<AudioData> {
    let mut file = File::open(path)?;
    skip_flac_id3(&mut file)?;
    let mut reader = flac_result(claxon::FlacReader::new(file))?;
    let info = reader.streaminfo();
    let channels = info.channels;
    if channels == 0 || channels > 2 {
        return format_err(format!(
            "unsupported FLAC channel count {channels} (mono/stereo only)"
        ));
    }
    if info.sample_rate == 0 {
        return format_err("FLAC has zero sample rate");
    }
    if info.bits_per_sample == 0 || info.bits_per_sample > 32 {
        return format_err(format!(
            "unsupported FLAC bit depth {}",
            info.bits_per_sample
        ));
    }
    if let Some(total) = info.samples {
        if total > MAX_AUDIO_DECODE_FRAMES {
            return format_err(
                "FLAC audio exceeds the maximum import length (10 minutes at 48 kHz)",
            );
        }
    }
    let bits = info.bits_per_sample as u16;
    let scale = 1.0f32 / (1u64 << (bits - 1)) as f32;
    let out = decode_flac_samples(&mut reader, scale, MAX_AUDIO_DECODE_FLOATS)?;
    if out.is_empty() {
        return format_err("FLAC contains no audio frames");
    }
    Ok(AudioData {
        sample_rate: info.sample_rate,
        channels: channels as u16,
        bits_per_sample: bits,
        samples: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_audio_extensions_case_insensitively() {
        for name in ["a.wav", "a.WAVE", "loop.MP3", "take.FlaC"] {
            assert!(is_supported_audio_path(Path::new(name)), "{name}");
        }
        for name in ["a.txt", "a.ogg", "a.mp3.bak", "mp3"] {
            assert!(!is_supported_audio_path(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn id3v2_length_handles_flags_and_footer() {
        let mut tag = vec![b'I', b'D', b'3', 4, 0, 0];
        // Synchsafe size 0x0000007f = 127 bytes; total header+body = 137.
        tag.extend_from_slice(&[0, 0, 0, 0x7f]);
        assert_eq!(id3v2_len(&tag), 137);
        // Footer flag adds 10 bytes.
        tag[5] = 0x10;
        assert_eq!(id3v2_len(&tag), 147);
        assert_eq!(id3v2_len(b"\xFF\xFB\x90\x00"), 0);
    }

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    #[test]
    fn decodes_mp3_with_id3_and_flac_stereo_fixtures() {
        let mp3 = load_audio_file(&fixture("tone_mono.mp3")).unwrap();
        assert_eq!(mp3.sample_rate, 44100);
        assert_eq!(mp3.channels, 1);
        assert!(
            (2000..=2700).contains(&mp3.samples.len()),
            "unexpected mp3 frame count {}",
            mp3.samples.len()
        );
        let mp3_peak = mp3.samples.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(mp3_peak > 0.05, "mp3 peak too low: {mp3_peak}");
        assert!(mp3
            .samples
            .iter()
            .all(|s| s.is_finite() && (-1.0..=1.0).contains(s)));

        let flac = load_audio_file(&fixture("tone_stereo.flac")).unwrap();
        assert_eq!(flac.sample_rate, 44100);
        assert_eq!(flac.channels, 2);
        assert_eq!(flac.bits_per_sample, 16);
        // Stereo FLAC stays interleaved stereo (2205 frames * 2 channels).
        assert_eq!(flac.samples.len(), 2205 * 2);
        let flac_peak = flac.samples.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(flac_peak > 0.05, "flac peak too low: {flac_peak}");
        assert!(flac
            .samples
            .iter()
            .all(|s| s.is_finite() && (-1.0..=1.0).contains(s)));
        let smp = audio_to_sample(&flac, "stereo");
        assert!(smp.is_stereo());
        assert_eq!(smp.frames(), 2205);
        assert_eq!(smp.channels(), 2);
    }

    #[test]
    fn flac_with_leading_id3_tag_is_decoded() {
        let flac_bytes = std::fs::read(fixture("tone_stereo.flac")).unwrap();
        let mut tagged = Vec::new();
        tagged.extend_from_slice(b"ID3\x04\x00\x00\x00\x00\x00\x04");
        tagged.extend_from_slice(&[0, 0, 0, 0]);
        tagged.extend_from_slice(&flac_bytes);
        let path = std::env::temp_dir().join(format!(
            "loomtrak_studio_tagged_{}_{}.flac",
            std::process::id(),
            "id3"
        ));
        std::fs::write(&path, tagged).unwrap();
        let decoded = load_audio_file(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(decoded.channels, 2);
        assert_eq!(decoded.samples.len(), 2205 * 2);
    }

    #[test]
    fn rejects_garbage_mp3_and_flac() {
        let dir = std::env::temp_dir().join(format!(
            "loomtrak_studio_bad_audio_{}_{}",
            std::process::id(),
            "garbage"
        ));
        let _ = std::fs::create_dir_all(&dir);
        let mp3 = dir.join("bad.mp3");
        let flac = dir.join("bad.flac");
        std::fs::write(&mp3, b"not really an mp3").unwrap();
        std::fs::write(&flac, b"not really a flac").unwrap();
        let mp3_err = load_audio_file(&mp3).unwrap_err().to_string();
        let flac_err = load_audio_file(&flac).unwrap_err().to_string();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(mp3_err.contains("MP3"), "{mp3_err}");
        assert!(flac_err.contains("FLAC"), "{flac_err}");
    }

    fn test_crc8(data: &[u8]) -> u8 {
        let mut crc = 0u8;
        for &b in data {
            crc ^= b;
            for _ in 0..8 {
                crc = if crc & 0x80 != 0 {
                    (crc << 1) ^ 0x07
                } else {
                    crc << 1
                };
            }
        }
        crc
    }

    fn test_crc16(data: &[u8]) -> u16 {
        let mut crc = 0u16;
        for &b in data {
            crc ^= (b as u16) << 8;
            for _ in 0..8 {
                crc = if crc & 0x8000 != 0 {
                    (crc << 1) ^ 0x8005
                } else {
                    crc << 1
                };
            }
        }
        crc
    }

    /// Minimal valid FLAC stream of `frame_count` stereo constant-subframe
    /// blocks (4096 frames each) with `streaminfo_samples` in STREAMINFO.
    fn constant_flac(frame_count: usize, streaminfo_samples: u64) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"fLaC");
        let mut si = Vec::with_capacity(34);
        si.extend_from_slice(&[0x10, 0x00, 0x10, 0x00]); // min/max block size 4096
        si.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // min/max frame size unknown
        let sr: u64 = 44100;
        let ch_m1: u64 = 1;
        let bps_m1: u64 = 15;
        si.push(((sr >> 12) & 0xff) as u8);
        si.push(((sr >> 4) & 0xff) as u8);
        si.push((((sr & 0xf) << 4) | (ch_m1 << 1) | (bps_m1 >> 4)) as u8);
        si.push((((bps_m1 & 0xf) << 4) | ((streaminfo_samples >> 32) & 0xf)) as u8);
        si.extend_from_slice(&(streaminfo_samples & 0xffff_ffff).to_be_bytes()[4..8]);
        si.extend_from_slice(&[0u8; 16]); // md5
        out.push(0x80); // last metadata block, type 0 (STREAMINFO)
        out.extend_from_slice(&[0x00, 0x00, 0x22]); // 34 bytes big-endian length
        out.extend_from_slice(&si);

        for idx in 0..frame_count {
            let mut frame = vec![0xFF, 0xF8, 0x79, 0x18]; // sync, blocksize-16, sr=44.1k, 2ch, bps=16
                                                          // UTF-8 coded frame number (supports up to 0x7FFF for 2-byte form)
            if idx < 0x80 {
                frame.push(idx as u8);
            } else {
                frame.push(0xC0 | ((idx >> 6) as u8 & 0x1f));
                frame.push(0x80 | (idx as u8 & 0x3f));
            }
            frame.extend_from_slice(&((4096u16 - 1).to_be_bytes()));
            let crc8 = test_crc8(&frame);
            frame.push(crc8);
            // Two constant subframes (type 000000, no wasted bits, 16-bit value 32767)
            for _ in 0..2 {
                frame.push(0x00);
                frame.extend_from_slice(&32767i16.to_be_bytes());
            }
            let crc16 = test_crc16(&frame);
            frame.extend_from_slice(&crc16.to_be_bytes());
            out.extend_from_slice(&frame);
        }
        out
    }

    #[test]
    fn flac_constant_subframe_bomb_is_capped_before_oom() {
        let dir = std::env::temp_dir().join(format!("loomtrak_flac_bomb_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        // 1) STREAMINFO declaring an oversized total sample count is rejected
        //    immediately from the tiny header alone.
        let hdr_path = dir.join("oversized_streaminfo.flac");
        std::fs::write(&hdr_path, constant_flac(0, MAX_AUDIO_DECODE_FRAMES + 1)).unwrap();
        let err = load_audio_file(&hdr_path).unwrap_err().to_string();
        assert!(err.contains("maximum import length"), "{err}");

        // 2) Constant subframes with unknown STREAMINFO length expand ~32,768x
        //    (20-byte block -> 4096 stereo frames = 8192 floats); decoding with
        //    a bounded helper must stop at the budget instead of reading all
        //    frames or allocating unbounded memory.
        let bomb_path = dir.join("const_bomb.flac");
        std::fs::write(&bomb_path, constant_flac(40, 0)).unwrap();
        let mut file = File::open(&bomb_path).unwrap();
        let mut reader = claxon::FlacReader::new(&mut file).unwrap();
        let budget = 50_000usize; // < 7 frames' worth (7 * 8192 = 57,344 floats)
        let err = decode_flac_samples(&mut reader, 1.0 / 32768.0, budget)
            .unwrap_err()
            .to_string();
        assert!(err.contains("maximum import length"), "{err}");

        // A stream within budget decodes cleanly through the same helper.
        let mut file2 = File::open(&bomb_path).unwrap();
        let mut reader2 = claxon::FlacReader::new(&mut file2).unwrap();
        let ok = decode_flac_samples(&mut reader2, 1.0 / 32768.0, 40 * 8192).unwrap();
        assert_eq!(ok.len(), 40 * 8192);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
