//! Процедурные звуки UI (rodio): клики, успех, ошибка. Без файлов.
//! Если аудиоустройства нет — звуки тихо отключаются.

use rodio::{buffer::SamplesBuffer, OutputStream, Sink};

pub struct SoundEngine {
    _stream: Option<OutputStream>,
    sink: Option<Sink>,
    pub enabled: bool,
}

impl SoundEngine {
    pub fn new() -> Self {
        let (stream, sink) = match OutputStream::try_default() {
            Ok((stream, handle)) => match Sink::try_new(&handle) {
                Ok(sink) => {
                    sink.set_volume(0.25);
                    (Some(stream), Some(sink))
                }
                Err(_) => (Some(stream), None),
            },
            Err(_) => (None, None),
        };
        SoundEngine {
            _stream: stream,
            sink,
            enabled: true,
        }
    }

    fn tone(&self, freq: f32, dur_ms: u64, vol: f32) {
        if !self.enabled {
            return;
        }
        let Some(sink) = &self.sink else {
            return;
        };
        let rate = 44100u32;
        let n = (rate as u64 * dur_ms / 1000) as usize;
        let mut samples = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f32 / rate as f32;
            // Мягкая огибающая: быстрый атаку, плавный спад.
            let env = (1.0 - (i as f32 / n as f32)).powf(1.5);
            samples.push((t * freq * std::f32::consts::TAU).sin() * env * vol);
        }
        sink.append(SamplesBuffer::new(1, rate, samples));
    }

    pub fn click(&self) {
        self.tone(1250.0, 35, 0.5);
    }

    pub fn toggle(&self) {
        self.tone(880.0, 45, 0.5);
    }

    pub fn success(&self) {
        self.tone(880.0, 70, 0.5);
        self.tone(1318.0, 110, 0.45);
    }

    pub fn error(&self) {
        self.tone(220.0, 140, 0.5);
    }

    pub fn launch(&self) {
        self.tone(660.0, 60, 0.5);
        self.tone(990.0, 90, 0.45);
    }
}
