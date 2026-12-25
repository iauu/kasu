pub const SAMPLE_RATE: usize = 48_000;

pub fn downmix_to_mono(pcm: &[f32]) -> Vec<f32> {
    pcm.chunks_exact(2).map(|c| 0.5 * (c[0] + c[1])).collect()
}

pub fn hop_for_fps(fps: usize) -> usize {
    SAMPLE_RATE / fps.max(1)
}

pub struct WindowIter<'a> {
    mono: &'a [f32],
    fft_size: usize,
    hop: usize,
    frame: usize,
    count: usize,
    buf: Vec<f32>,
}

impl<'a> WindowIter<'a> {
    pub fn new(mono: &'a [f32], fft_size: usize, hop: usize) -> Self {
        let hop = hop.max(1);
        let count = mono.len().div_ceil(hop);
        Self {
            mono,
            fft_size,
            hop,
            frame: 0,
            count,
            buf: vec![0.0; fft_size],
        }
    }

    pub fn total_frames(&self) -> usize {
        self.count
    }

    pub fn next_window(&mut self) -> Option<&[f32]> {
        if self.frame >= self.count {
            return None;
        }
        let center = (self.frame * self.hop) as isize;
        let half = (self.fft_size / 2) as isize;
        for (j, slot) in self.buf.iter_mut().enumerate() {
            let idx = center + j as isize - half;
            *slot = if idx >= 0 && (idx as usize) < self.mono.len() {
                self.mono[idx as usize]
            } else {
                0.0
            };
        }
        self.frame += 1;
        Some(&self.buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmixes_stereo() {
        assert_eq!(downmix_to_mono(&[1.0, 0.0, 0.0, 1.0]), vec![0.5, 0.5]);
    }

    #[test]
    fn hop_matches_sample_rate() {
        assert_eq!(hop_for_fps(60), 800);
        assert_eq!(hop_for_fps(30), 1600);
    }

    #[test]
    fn windows_are_centered_and_zero_padded() {
        let mono = [1.0, 2.0, 3.0, 4.0];
        let mut it = WindowIter::new(&mono, 2, 1);
        assert_eq!(it.total_frames(), 4);
        assert_eq!(it.next_window().unwrap(), &[0.0, 1.0]);
        assert_eq!(it.next_window().unwrap(), &[1.0, 2.0]);
        assert_eq!(it.next_window().unwrap(), &[2.0, 3.0]);
        assert_eq!(it.next_window().unwrap(), &[3.0, 4.0]);
        assert!(it.next_window().is_none());
    }
}
