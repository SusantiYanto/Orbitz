use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{Receiver, Sender, unbounded};
use orbitz_core::fsm::SfxCue;
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
struct PlayRequest {
    cue: SfxCue,
    volume: f32,
}

/// Non-blocking, ultra-light procedural Micro-SFX player.
/// Lazily spawns the background audio worker only on the first audible cue (zero threads at startup
/// or when SFX is disabled) and suspends the OS audio stream after 4 seconds of silence.
pub struct SfxEngine {
    tx: OnceLock<Sender<PlayRequest>>,
}

impl SfxEngine {
    pub fn spawn() -> Self {
        Self {
            tx: OnceLock::new(),
        }
    }

    pub fn play(&self, cue: SfxCue, enabled: bool, volume: f32) {
        if !enabled || volume <= 0.001 {
            return;
        }
        let sender = self.tx.get_or_init(|| {
            let (tx, rx) = unbounded::<PlayRequest>();
            let _ = thread::Builder::new()
                .name("orbitz-sfx".to_string())
                .spawn(move || audio_worker(rx));
            tx
        });
        let _ = sender.try_send(PlayRequest {
            cue,
            volume: volume.clamp(0.0, 1.0),
        });
    }
}

struct ActiveVoice {
    samples: Vec<f32>,
    pos: usize,
}

type VoiceList = Arc<Mutex<Vec<ActiveVoice>>>;

fn audio_worker(rx: Receiver<PlayRequest>) {
    let active_voices: VoiceList = Arc::new(Mutex::new(Vec::new()));

    while let Ok(first_req) = rx.recv() {
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            continue;
        };
        let Ok(config) = device.default_output_config() else {
            continue;
        };
        let sample_rate = config.sample_rate().0 as f32;
        let channels = config.channels() as usize;

        let voices_cb = Arc::clone(&active_voices);
        let stream_res = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config.into(),
                move |data: &mut [f32], _| mix_into_f32(data, channels, &voices_cb),
                |err| log::debug!("SFX stream error: {err}"),
                None,
            ),
            cpal::SampleFormat::F64 => {
                let mut scratch = Vec::with_capacity(2048);
                device.build_output_stream(
                    &config.into(),
                    move |data: &mut [f64], _| {
                        scratch.resize(data.len(), 0.0);
                        mix_into_f32(&mut scratch, channels, &voices_cb);
                        for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                            *dst = src.clamp(-1.0, 1.0) as f64;
                        }
                    },
                    |err| log::debug!("SFX stream error: {err}"),
                    None,
                )
            }
            cpal::SampleFormat::I16 => {
                let mut scratch = Vec::with_capacity(2048);
                device.build_output_stream(
                    &config.into(),
                    move |data: &mut [i16], _| {
                        scratch.resize(data.len(), 0.0);
                        mix_into_f32(&mut scratch, channels, &voices_cb);
                        for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                            *dst = (src.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                        }
                    },
                    |err| log::debug!("SFX stream error: {err}"),
                    None,
                )
            }
            cpal::SampleFormat::I32 => {
                let mut scratch = Vec::with_capacity(2048);
                device.build_output_stream(
                    &config.into(),
                    move |data: &mut [i32], _| {
                        scratch.resize(data.len(), 0.0);
                        mix_into_f32(&mut scratch, channels, &voices_cb);
                        for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                            *dst = (src.clamp(-1.0, 1.0) as f64 * i32::MAX as f64) as i32;
                        }
                    },
                    |err| log::debug!("SFX stream error: {err}"),
                    None,
                )
            }
            cpal::SampleFormat::U16 => {
                let mut scratch = Vec::with_capacity(2048);
                device.build_output_stream(
                    &config.into(),
                    move |data: &mut [u16], _| {
                        scratch.resize(data.len(), 0.0);
                        mix_into_f32(&mut scratch, channels, &voices_cb);
                        for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                            *dst = ((src.clamp(-1.0, 1.0) * 0.5 + 0.5) * u16::MAX as f32) as u16;
                        }
                    },
                    |err| log::debug!("SFX stream error: {err}"),
                    None,
                )
            }
            _ => continue,
        };

        let Ok(stream) = stream_res else {
            continue;
        };
        if stream.play().is_err() {
            continue;
        }

        // Only enqueue voice AFTER stream successfully started (prevents voice leak on device failure)
        // and prepend 4ms silent pre-roll on cold wake so WASAPI/Bluetooth hardware never clips onset.
        if let Ok(mut guard) = active_voices.lock() {
            guard.clear();
            let pre_roll = (sample_rate * 0.004) as usize;
            let mut samples = vec![0.0_f32; pre_roll];
            samples.extend(synthesize_cue(first_req.cue, first_req.volume, sample_rate));
            guard.push(ActiveVoice { samples, pos: 0 });
        }

        // Keep stream warm for 4s while user is actively sweeping sectors; drop cleanly when idle.
        let mut last_activity = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(120)) {
                Ok(req) => {
                    last_activity = Instant::now();
                    if let Ok(mut guard) = active_voices.lock() {
                        guard.retain(|v| v.pos < v.samples.len());
                        if guard.len() < 8 {
                            guard.push(ActiveVoice {
                                samples: synthesize_cue(req.cue, req.volume, sample_rate),
                                pos: 0,
                            });
                        }
                    }
                }
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                    let empty = active_voices
                        .lock()
                        .map(|mut g| {
                            g.retain(|v| v.pos < v.samples.len());
                            g.is_empty()
                        })
                        .unwrap_or(true);
                    if empty && last_activity.elapsed() > Duration::from_secs(4) {
                        break;
                    }
                }
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return,
            }
        }
        drop(stream);
    }
}

fn mix_into_f32(data: &mut [f32], channels: usize, voices: &VoiceList) {
    data.fill(0.0);
    let Ok(mut guard) = voices.try_lock() else {
        return;
    };
    let frames = data.len() / channels.max(1);
    for voice in guard.iter_mut() {
        for f in 0..frames {
            if voice.pos >= voice.samples.len() {
                break;
            }
            let sample = voice.samples[voice.pos];
            voice.pos += 1;
            for ch in 0..channels {
                data[f * channels + ch] = (data[f * channels + ch] + sample).clamp(-0.95, 0.95);
            }
        }
    }
}

/// Computes exact instantaneous phase of a linear chirp from `f0` to `f1` over duration `dur`:
/// $\phi(t) = 2\pi \left(f_0 t + \frac{f_1 - f_0}{2 D} t^2\right)$.
#[inline]
fn linear_chirp_phase(f0: f32, f1: f32, t: f32, dur: f32) -> f32 {
    TAU * (f0 * t + 0.5 * (f1 - f0) * t * t / dur.max(1e-6))
}

/// Synthesizes crisp, short, non-fatiguing mechanical anime HUD audio cues.
pub fn synthesize_cue(cue: SfxCue, volume: f32, sample_rate: f32) -> Vec<f32> {
    let gain = volume.clamp(0.0, 1.0) * 0.32;
    match cue {
        SfxCue::Open => {
            // 28ms crisp aperture snap (exact linear chirp 680 -> 1320 Hz)
            let dur = 0.028_f32;
            let len = (sample_rate * dur) as usize;
            (0..len)
                .map(|i| {
                    let t = i as f32 / sample_rate;
                    let norm = i as f32 / len as f32;
                    let env = (1.0 - norm).powf(2.2) * (norm * 14.0).min(1.0);
                    let phase = linear_chirp_phase(680.0, 1320.0, t, dur);
                    phase.sin() * env * gain
                })
                .collect()
        }
        SfxCue::SectorTick { index } => {
            // 16ms ultra-clean mechanical detent tick; climbs +3.5% pitch per sector
            let len = (sample_rate * 0.016) as usize;
            let base_freq = 1040.0 * (1.0 + (index % 8) as f32 * 0.035);
            (0..len)
                .map(|i| {
                    let t = i as f32 / sample_rate;
                    let norm = i as f32 / len as f32;
                    let env = (1.0 - norm).powf(3.0) * (norm * 20.0).min(1.0);
                    let sig = (TAU * base_freq * t).sin() * 0.75
                        + (TAU * base_freq * 2.0 * t).sin() * 0.25;
                    sig * env * gain * 0.85
                })
                .collect()
        }
        SfxCue::Confirm => {
            // 48ms crisp crystalline harmonic confirmation (1175 Hz + 1760 Hz fifth)
            let len = (sample_rate * 0.048) as usize;
            (0..len)
                .map(|i| {
                    let t = i as f32 / sample_rate;
                    let norm = i as f32 / len as f32;
                    let env = (1.0 - norm).powf(2.0) * (norm * 22.0).min(1.0);
                    let sig = (TAU * 1174.66 * t).sin() * 0.65
                        + (TAU * 1760.0 * t).sin() * 0.35;
                    sig * env * gain
                })
                .collect()
        }
        SfxCue::Cancel => {
            // 22ms muted low downward detent (exact linear chirp 420 -> 240 Hz)
            let dur = 0.022_f32;
            let len = (sample_rate * dur) as usize;
            (0..len)
                .map(|i| {
                    let t = i as f32 / sample_rate;
                    let norm = i as f32 / len as f32;
                    let env = (1.0 - norm).powf(2.4) * (norm * 16.0).min(1.0);
                    let phase = linear_chirp_phase(420.0, 240.0, t, dur);
                    phase.sin() * env * gain * 0.8
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesized_cues_are_bounded_and_nonzero() {
        for cue in [
            SfxCue::Open,
            SfxCue::SectorTick { index: 3 },
            SfxCue::Confirm,
            SfxCue::Cancel,
        ] {
            let pcm = synthesize_cue(cue, 0.5, 48_000.0);
            assert!(!pcm.is_empty());
            let max_amp = pcm.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
            assert!(max_amp > 0.01 && max_amp <= 1.0, "cue={cue:?} max={max_amp}");
        }
    }

    #[test]
    fn chirp_tail_frequencies_match_target_bounds() {
        let sr = 48_000.0_f32;
        let est_tail_freq = |pcm: &[f32]| -> f32 {
            let start = (pcm.len() as f32 * 0.75) as usize;
            let tail = &pcm[start..];
            let mut zc = 0usize;
            for w in tail.windows(2) {
                if (w[0] <= 0.0 && w[1] > 0.0) || (w[0] >= 0.0 && w[1] < 0.0) {
                    zc += 1;
                }
            }
            (zc as f32 / 2.0) / (tail.len() as f32 / sr)
        };

        let open_f = est_tail_freq(&synthesize_cue(SfxCue::Open, 1.0, sr));
        assert!(
            (1100.0..=1400.0).contains(&open_f),
            "Open tail freq should be ~1240 Hz, got {open_f}"
        );

        let cancel_f = est_tail_freq(&synthesize_cue(SfxCue::Cancel, 1.0, sr));
        assert!(
            (200.0..=340.0).contains(&cancel_f),
            "Cancel tail freq should be ~260 Hz, got {cancel_f}"
        );
    }
}
