#![allow(dead_code)]
use rodio::Source;
use std::time::Duration;

use crate::sound_effects::Frequency;

impl Iterator for SquareWave {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let time_in_period = (self.t % self.period) * 2;
        let val = if time_in_period < self.period {
            0.5
        } else {
            -0.5
        };

        self.t += 1;

        Some(val)
    }
}

pub(crate) struct SquareWave {
    sample_rate: u32,
    period: u32,
    t: u32,
}

impl SquareWave {
    pub fn new(sample_rate: u32, freq: Frequency) -> Self {
        let period = (sample_rate as f32 / f32::from(freq)).round() as u32;
        SquareWave {
            sample_rate,
            period,
            t: 0,
        }
    }
}

impl Source for SquareWave {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        1
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
