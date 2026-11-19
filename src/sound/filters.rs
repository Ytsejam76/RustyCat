#![allow(unused)]
// y[n] = y[n-1] + a * (x[n] - y[n-1])
// a = 1 - exp(-2*pi*fc/fs)
pub struct LowPass<I> {
    inner: I,
    a: f32,
    y: f32,
}

impl<I> LowPass<I> {
    pub fn new(inner: I, cutoff_hz: f32, sample_rate: f32) -> Self {
        let a = 1.0 - (-2.0 * std::f32::consts::PI * cutoff_hz / sample_rate).exp();
        Self { inner, a, y: 0.0 }
    }

    pub fn set_wave(&mut self, inner: I) {
        self.inner = inner;
    }
}

impl<I: Iterator<Item = f32>> Iterator for LowPass<I> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.inner.next().map(|x| {
            self.y += self.a * (x - self.y);
            self.y
        })
    }
}

pub struct BiquadLP<I> {
    inner: I,
    // coefficients
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    // state
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl<I> BiquadLP<I> {
    pub fn new(inner: I, cutoff_hz: f32, sample_rate: f32) -> Self {
        let fc = cutoff_hz / sample_rate; // normalized (0..0.5)
        let w0 = 2.0 * std::f32::consts::PI * fc;
        let cosw0 = w0.cos();
        let sinw0 = w0.sin();
        let q = 1.0 / std::f32::consts::SQRT_2; // Butterworth
        let alpha = sinw0 / (2.0 * q);

        let b0 = (1.0 - cosw0) / 2.0;
        let b1 = 1.0 - cosw0;
        let b2 = (1.0 - cosw0) / 2.0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cosw0;
        let a2 = 1.0 - alpha;

        let b0 = b0 / a0;
        let b1 = b1 / a0;
        let b2 = b2 / a0;
        let a1 = a1 / a0;
        let a2 = a2 / a0;

        Self {
            inner,
            b0,
            b1,
            b2,
            a1,
            a2,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }
}

impl<I: Iterator<Item = f32>> Iterator for BiquadLP<I> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.inner.next().map(|x0| {
            let y0 = self.b0 * x0 + self.b1 * self.x1 + self.b2 * self.x2
                - self.a1 * self.y1
                - self.a2 * self.y2;
            self.x2 = self.x1;
            self.x1 = x0;
            self.y2 = self.y1;
            self.y1 = y0;
            y0
        })
    }
}
