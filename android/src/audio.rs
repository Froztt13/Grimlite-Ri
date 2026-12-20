//! Native Android AAudio [`AudioBackend`] for Ruffle (`API 26+`).
//!
//! Uses `ndk::audio` directly instead of `cpal` so we avoid JNI `AudioTrack.getMinBufferSize`
//! probing, avoid 192 kHz over-resampling, support seamless recovery when headphones or Bluetooth
//! audio routes disconnect (`AAUDIO_ERROR_DISCONNECTED`), and integrate with Ruffle's silent-mode
//! background mixer so paused/inactive tabs burn zero audio CPU.

#![cfg(target_os = "android")]

use ndk::audio::{
    AudioCallbackResult, AudioDirection, AudioError, AudioFormat, AudioPerformanceMode,
    AudioSharingMode, AudioStream, AudioStreamBuilder, AudioStreamState,
};
use ruffle_core::backend::audio::{
    AudioBackend, AudioMixer, AudioMixerProxy, DecodeError, RegisterError, SoundHandle,
    SoundInstanceHandle, SoundStreamInfo, SoundTransform, swf,
};
use ruffle_core::impl_audio_mixer_backend;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const OUTPUT_CHANNELS: u8 = 2;
/// Minimum interval between automatic stream reopen attempts if the audio server is restarting.
const REOPEN_COOLDOWN: Duration = Duration::from_millis(500);

/// Preferred `(sample_rate_hz, format)` order: 48 kHz float is Android AudioFlinger's native
/// zero-resample mixer path on almost all API 26+ devices.
const STREAM_CANDIDATES: [(u32, AudioFormat); 4] = [
    (48_000, AudioFormat::PCM_Float),
    (48_000, AudioFormat::PCM_I16),
    (44_100, AudioFormat::PCM_Float),
    (44_100, AudioFormat::PCM_I16),
];

pub struct AndroidAudioBackend {
    mixer: AudioMixer,
    sample_rate: u32,
    stream: Option<AudioStream>,
    disconnected: Arc<AtomicBool>,
    paused: bool,
    last_reopen_attempt: Option<Instant>,
}

impl AndroidAudioBackend {
    pub fn new() -> Result<Self, AudioError> {
        let mut last_err = AudioError::Unavailable;
        for (sample_rate, format) in STREAM_CANDIDATES {
            let mixer = AudioMixer::new(OUTPUT_CHANNELS, sample_rate);
            let disconnected = Arc::new(AtomicBool::new(false));
            match open_output_stream(sample_rate, format, mixer.proxy(), Arc::clone(&disconnected))
            {
                Ok(stream) => {
                    if let Err(err) = stream.request_start() {
                        log::warn!(
                            "AAudio request_start failed ({sample_rate} Hz, {format:?}): {err:?}"
                        );
                        last_err = err;
                        continue;
                    }
                    log::info!(
                        "AndroidAudioBackend (AAudio): {} Hz, {} ch, {:?}, burst={} frames, buf={}/{}",
                        stream.sample_rate(),
                        stream.channel_count(),
                        stream.format(),
                        stream.frames_per_burst(),
                        stream.buffer_size_in_frames(),
                        stream.buffer_capacity_in_frames(),
                    );
                    return Ok(Self {
                        mixer,
                        sample_rate,
                        stream: Some(stream),
                        disconnected,
                        paused: false,
                        last_reopen_attempt: None,
                    });
                }
                Err(err) => {
                    log::debug!(
                        "AAudio open candidate ({sample_rate} Hz, {format:?}) failed: {err:?}"
                    );
                    last_err = err;
                }
            }
        }
        Err(last_err)
    }

    fn reopen_stream(&mut self) {
        if let Some(last) = self.last_reopen_attempt
            && last.elapsed() < REOPEN_COOLDOWN
        {
            return;
        }
        self.last_reopen_attempt = Some(Instant::now());

        // Drop the old/disconnected stream on the engine thread before opening a replacement.
        self.stream = None;
        self.disconnected.store(false, Ordering::Release);

        for format in [AudioFormat::PCM_Float, AudioFormat::PCM_I16] {
            match open_output_stream(
                self.sample_rate,
                format,
                self.mixer.proxy(),
                Arc::clone(&self.disconnected),
            ) {
                Ok(stream) => {
                    if let Err(err) = stream.request_start() {
                        log::warn!(
                            "AAudio reopen request_start failed ({} Hz, {format:?}): {err:?}",
                            self.sample_rate
                        );
                        continue;
                    }
                    log::info!(
                        "AndroidAudioBackend: reopened AAudio stream ({} Hz, {format:?})",
                        self.sample_rate
                    );
                    self.stream = Some(stream);
                    return;
                }
                Err(err) => {
                    log::debug!(
                        "AAudio reopen candidate ({} Hz, {format:?}) failed: {err:?}",
                        self.sample_rate
                    );
                }
            }
        }
        log::warn!("AndroidAudioBackend: failed to reopen AAudio stream; will retry");
    }

    fn is_stream_dead(&self) -> bool {
        if self.disconnected.load(Ordering::Acquire) {
            return true;
        }
        match &self.stream {
            None => true,
            Some(stream) => matches!(
                stream.state(),
                AudioStreamState::Disconnected
                    | AudioStreamState::Closing
                    | AudioStreamState::Closed
            ),
        }
    }
}

impl AudioBackend for AndroidAudioBackend {
    impl_audio_mixer_backend!(mixer);

    fn play(&mut self) {
        self.paused = false;
        self.mixer.leave_silent_mode();

        if self.is_stream_dead() {
            self.last_reopen_attempt = None;
            self.reopen_stream();
            return;
        }

        if let Some(stream) = &self.stream {
            let state = stream.state();
            if matches!(
                state,
                AudioStreamState::Started | AudioStreamState::Starting
            ) {
                return;
            }
            if let Err(err) = stream.request_start() {
                log::warn!("AAudio request_start failed ({err:?}); reopening stream");
                self.last_reopen_attempt = None;
                self.reopen_stream();
            }
        }
    }

    fn pause(&mut self) {
        if self.paused {
            return;
        }
        self.paused = true;
        self.mixer.enter_silent_mode();

        if let Some(stream) = &self.stream
            && let Err(err) = stream.request_pause()
        {
            log::debug!("AAudio request_pause returned {err:?}");
            if matches!(err, AudioError::Disconnected) {
                self.disconnected.store(true, Ordering::Release);
            }
        }
    }

    fn tick(&mut self) {
        if self.paused {
            self.mixer.reap_exhausted_sounds();
            return;
        }
        if self.is_stream_dead() {
            self.reopen_stream();
        }
    }
}

fn open_output_stream(
    sample_rate: u32,
    format: AudioFormat,
    proxy: AudioMixerProxy,
    disconnected: Arc<AtomicBool>,
) -> Result<AudioStream, AudioError> {
    let channels = usize::from(OUTPUT_CHANNELS);
    let stream = AudioStreamBuilder::new()?
        .direction(AudioDirection::Output)
        .sharing_mode(AudioSharingMode::Shared)
        // Use normal mixer latency instead of RT LowLatency (which wakes up at 250-500 Hz
        // and contends with the Flash engine/render threads on mobile big cores).
        .performance_mode(AudioPerformanceMode::None)
        .channel_count(i32::from(OUTPUT_CHANNELS))
        .sample_rate(sample_rate as i32)
        .format(format)
        .data_callback(Box::new(move |_stream, data, num_frames| {
            if num_frames <= 0 || data.is_null() {
                return AudioCallbackResult::Continue;
            }
            let sample_count = (num_frames as usize) * channels;
            match format {
                AudioFormat::PCM_Float => {
                    // SAFETY: AAudio guarantees `data` points to `num_frames * channels` writable `f32` samples.
                    let slice =
                        unsafe { std::slice::from_raw_parts_mut(data.cast::<f32>(), sample_count) };
                    proxy.mix::<f32>(slice);
                }
                AudioFormat::PCM_I16 => {
                    // SAFETY: AAudio guarantees `data` points to `num_frames * channels` writable `i16` samples.
                    let slice =
                        unsafe { std::slice::from_raw_parts_mut(data.cast::<i16>(), sample_count) };
                    proxy.mix::<i16>(slice);
                }
                _ => {}
            }
            AudioCallbackResult::Continue
        }))
        .error_callback(Box::new(move |_stream, error| {
            // Never close or reopen the stream from inside the AAudio error callback;
            // signal the engine thread so `tick()` / `play()` recovers cleanly.
            log::warn!("AAudio stream error callback: {error:?}");
            disconnected.store(true, Ordering::Release);
        }))
        .open_stream()?;

    // Buffer at 4x hardware burst (~20-32 ms) to minimize audio callback wakeups and avoid
    // underruns during heavy Flash frames.
    let burst = stream.frames_per_burst();
    let capacity = stream.buffer_capacity_in_frames();
    if burst > 0 && capacity > 0 {
        let target_frames = (burst * 4).min(capacity);
        let _ = stream.set_buffer_size_in_frames(target_frames);
    }

    Ok(stream)
}
