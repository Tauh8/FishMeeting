// The writer never waits for network I/O. Keep a bounded 60 s PCM ring per
// track, addressed in original sample offsets across WebSocket reconnects.
use std::{collections::VecDeque, sync::Mutex};
use tokio::sync::Notify;

pub(super) struct Window {
    pub rate: usize,
    first: usize,
    pub cursor: usize,
    pub high_water: usize,
    pub confirmed: usize,
    pub finished: bool,
    pauses: VecDeque<usize>,
    samples: VecDeque<i16>,
}
impl Window {
    fn new(rate: usize) -> Self {
        Self {
            rate,
            first: 0,
            cursor: 0,
            high_water: 0,
            confirmed: 0,
            finished: false,
            pauses: VecDeque::new(),
            samples: VecDeque::with_capacity(rate * 60),
        }
    }
    fn end(&self) -> usize {
        self.first + self.samples.len()
    }
    fn append(&mut self, pcm: &[i16]) {
        let capacity = self.rate * 60;
        let overflow = (self.samples.len() + pcm.len()).saturating_sub(capacity);
        self.first += overflow;
        self.samples.drain(..overflow.min(self.samples.len()));
        self.samples
            .extend(&pcm[pcm.len().saturating_sub(capacity)..]);
    }
    pub fn lost(&self) -> bool {
        self.cursor < self.first
    }
    pub fn boundary(&self) -> usize {
        self.pauses.front().copied().unwrap_or_else(|| self.end())
    }
    pub fn draining(&self) -> bool {
        self.finished || !self.pauses.is_empty()
    }
    pub fn advance(&mut self) {
        while self.pauses.front().is_some_and(|n| *n <= self.cursor) {
            self.confirmed = self.confirmed.max(self.pauses.pop_front().unwrap());
        }
    }
    pub fn available(&self) -> bool {
        let count = self.boundary().saturating_sub(self.cursor);
        count >= self.rate * 80 / 1000 || self.draining() && count > 0
    }
    // A reconnect may begin exactly at the expanding front of a full ring.
    // Snapshot up to two seconds of the oldest audio so a callback arriving
    // during socket I/O cannot continuously evict the next packet. Do not
    // advance cursor or high_water until each send succeeds.
    pub fn reserve_head(&self) -> VecDeque<Vec<u8>> {
        let mut packets = VecDeque::new();
        let mut position = self.cursor;
        let packet = self.rate * 80 / 1000;
        while packets.len() < 25 && position < self.boundary() {
            if !self.draining() && self.boundary() - position < packet {
                break;
            }
            packets.push_back(self.packet_at(position));
            position += packet;
        }
        packets
    }
    pub fn packet(&self) -> Vec<u8> {
        self.packet_at(self.cursor)
    }
    fn packet_at(&self, position: usize) -> Vec<u8> {
        let count = (self.boundary() - position).min(self.rate * 80 / 1000);
        self.samples
            .range(position - self.first..position - self.first + count)
            .flat_map(|s| s.to_le_bytes())
            .collect()
    }
    pub fn sent(&mut self, bytes: usize) {
        self.cursor += bytes / 2;
        self.high_water = self.high_water.max(self.cursor);
    }
    pub fn acknowledge(&mut self, seconds: f64) {
        self.confirmed = self
            .confirmed
            .max(((seconds * self.rate as f64).round() as usize).min(self.cursor));
    }
    pub fn rewind(&mut self) {
        self.cursor = self.first.max(self.confirmed);
    }
    // Copy only the middle of a long turn. Conversion and ONNX inference happen outside the lock.
    pub fn voice(&self, start: f64, end: f64) -> Vec<i16> {
        if start < 0. || end - start < 1.5 || end >= 864000. {
            return Vec::new();
        }
        let duration = (end - start).min(5.);
        let offset = ((start + (end - start - duration) / 2.) * self.rate as f64).round() as usize;
        if offset < self.first || offset >= self.end() {
            return Vec::new();
        }
        let stop = (offset + (duration * self.rate as f64) as usize).min(self.end());
        self.samples
            .range(offset - self.first..stop - self.first)
            .copied()
            .collect()
    }
}

pub(super) struct Feed {
    pub state: Mutex<Window>,
    pub changed: Notify,
    closed: Notify,
}
impl Feed {
    pub fn new(rate: u32) -> Self {
        Self {
            state: Mutex::new(Window::new(rate as usize)),
            changed: Notify::new(),
            closed: Notify::new(),
        }
    }
    pub fn append(&self, pcm: &[i16]) {
        let mut state = self.state.lock().unwrap();
        let notify = !state.available();
        state.append(pcm);
        if notify && state.available() {
            self.changed.notify_one();
        }
    }
    pub fn pause(&self) {
        let mut state = self.state.lock().unwrap();
        let end = state.end();
        if end > 0 && state.pauses.back() != Some(&end) {
            state.pauses.push_back(end);
            self.changed.notify_one();
        }
    }
    pub fn finish(&self) {
        self.state.lock().unwrap().finished = true;
        self.closed.notify_one();
        self.changed.notify_one();
    }
    pub async fn closed(&self) {
        self.closed.notified().await;
    }
}

// Fractional phase persists across device callbacks. Local playback is fixed
// at 16 kHz even when a different rate was selected for the live ASR socket.
pub(crate) struct Resampler {
    input: u32,
    output: u32,
    clock: u32,
    sum: f32,
    count: u32,
    previous: Option<f32>,
}
impl Resampler {
    pub fn new(input: u32, output: u32) -> Self {
        Self {
            input,
            output,
            clock: 0,
            sum: 0.,
            count: 0,
            previous: None,
        }
    }
    pub fn push(&mut self, sample: f32, mut emit: impl FnMut(f32)) {
        self.clock += self.output;
        if self.input >= self.output {
            self.sum += sample;
            self.count += 1;
            if self.clock >= self.input {
                self.clock -= self.input;
                emit(self.sum / self.count as f32);
                self.sum = 0.;
                self.count = 0;
            }
        } else {
            let before = self.previous.replace(sample).unwrap_or(sample);
            while self.clock >= self.input {
                self.clock -= self.input;
                emit(sample + (before - sample) * self.clock as f32 / self.output as f32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_includes_failed_send_excludes_ack_and_keeps_tail() {
        for rate in [8000, 16000, 24000, 48000] {
            let mut w = Window::new(rate);
            let block = rate * 80 / 1000;
            w.append(&vec![1; block]);
            assert_eq!(w.packet().len(), block * 2);
            w.sent(block * 2);
            w.acknowledge(0.08);
            w.append(&vec![2; block]);
            w.sent(block * 2);
            w.append(&[3, 3, 3]);
            assert!(!w.available());
            w.rewind();
            assert_eq!(w.packet(), [2i16.to_le_bytes()].repeat(block).concat());
            w.sent(block * 2);
            w.finished = true;
            assert!(w.available());
            assert_eq!(w.packet(), vec![3, 0, 3, 0, 3, 0]);
            w.sent(6);
            assert!(!w.available());
        }
    }
    #[test]
    fn backlog_is_bounded_and_never_replays_expired_audio() {
        let mut w = Window::new(16000);
        w.append(&vec![2; 16000 * 62]);
        assert!(w.lost());
        w.rewind();
        assert_eq!(w.cursor, 32000);
        assert_eq!(w.samples.len(), 16000 * 60);
        assert!(w.voice(0., 2.).is_empty());
        assert_eq!(w.voice(3., 14.).len(), 80000);
        w.sent(16000 * 60 * 2);
        w.append(&vec![3; 16000]);
        assert!(!w.lost());
        w.acknowledge(200.);
        w.rewind();
        assert_eq!(w.cursor, 16000 * 62);
    }
    #[test]
    fn wire_rate_is_independent_of_capture_and_playback() {
        for source in [8000, 16000, 44100, 48000] {
            for target in [8000, 16000, 24000, 48000] {
                let mut r = Resampler::new(source, target);
                let mut count = 0;
                for _ in 0..source {
                    r.push(0.25, |v| {
                        assert_eq!(v, 0.25);
                        count += 1;
                    });
                }
                assert_eq!(count, target);
            }
        }
    }
}
