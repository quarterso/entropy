//! Which frequencies are in a signal: Welch's way, with a Hann window over pieces that overlap by half.

use std::f64::consts::TAU;

/// The Fourier transform in place. The length is a power of two.
pub fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    if n < 2 {
        return;
    }
    debug_assert!(n.is_power_of_two() && im.len() == n);
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let half = len / 2;
        let turn: Vec<(f64, f64)> = (0..half).map(|k| (-TAU * k as f64 / len as f64).sin_cos()).collect();
        for from in (0..n).step_by(len) {
            for (k, (s, c)) in turn.iter().enumerate() {
                let (a, b) = (from + k, from + k + half);
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        len *= 2;
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spectrum {
    pub frequency: Vec<f64>,
    /// The height of a sine wave of that frequency, in the unit of the signal.
    pub height: Vec<f64>,
    /// The strongest ones, the highest first: frequency and height.
    pub peaks: Vec<(f64, f64)>,
    pub pieces: usize,
    /// Samples a second.
    pub rate: f64,
}

/// The spectrum of a signal over its time. The samples have to come evenly; small changes are taken as even.
pub fn spectrum(t: &[f64], v: &[f64]) -> Result<Spectrum, String> {
    let pairs: Vec<(f64, f64)> = t.iter().zip(v).filter(|(a, b)| a.is_finite() && b.is_finite()).map(|(a, b)| (*a, *b)).collect();
    if pairs.len() < 16 {
        return Err("at least 16 points are needed".into());
    }
    // A sweep up and down again has no one time axis, and laying it on a grid would end nowhere.
    if pairs.windows(2).any(|w| w[1].0 < w[0].0) {
        return Err("the time does not increase".into());
    }
    let mut d: Vec<f64> = pairs.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let m = d.len() / 2;
    let step = *d.select_nth_unstable_by(m, f64::total_cmp).1;
    if !(step > 0.) {
        return Err("the time does not increase".into());
    }
    // Whether a time step is another one than the usual. 3 ms beside 2 ms is not: that is 400 Hz written in whole milliseconds.
    let odd = |w: &[(f64, f64)]| ((w[1].0 - w[0].0) / step - 1.).abs() > 0.5 + 1e-6;
    let uneven = pairs.windows(2).filter(|w| odd(w)).count();
    let gridded = uneven * 100 > pairs.len();
    let signal: Vec<f64> = if gridded {
        // Put on an even grid, on the straight lines between the points.
        let n = ((pairs[pairs.len() - 1].0 - pairs[0].0) / step) as usize + 1;
        if n > 50_000_000 {
            return Err("the samples are too unevenly spaced".into());
        }
        let mut i = 0;
        (0..n).map(|k| {
            let at = pairs[0].0 + k as f64 * step;
            while i + 2 < pairs.len() && pairs[i + 1].0 < at {
                i += 1;
            }
            let (a, b) = (pairs[i], pairs[i + 1]);
            a.1 + (b.1 - a.1) * ((at - a.0) / (b.0 - a.0).max(1e-300)).clamp(0., 1.)
        }).collect()
    } else {
        pairs.iter().map(|p| p.1).collect()
    };
    let n = signal.len();
    if n < 16 {
        return Err("at least 16 points are needed, evenly spaced in time".into());
    }
    // Long pieces tell frequencies apart, many pieces quiet the noise.
    let size = (n / 8).next_power_of_two().clamp(16, 65_536).min(if n.is_power_of_two() { n } else { n.next_power_of_two() / 2 });
    let window: Vec<f64> = (0..size).map(|i| 0.5 - 0.5 * (TAU * i as f64 / size as f64).cos()).collect();
    let gain: f64 = window.iter().sum();
    let mut power = vec![0.; size / 2 + 1];
    let mut pieces = 0;
    let mut from = 0;
    while from + size <= n {
        let part = &signal[from..from + size];
        let mean = part.iter().sum::<f64>() / size as f64;
        let mut re: Vec<f64> = part.iter().zip(&window).map(|(x, w)| (x - mean) * w).collect();
        let mut im = vec![0.; size];
        fft(&mut re, &mut im);
        power.iter_mut().enumerate().for_each(|(k, p)| *p += re[k] * re[k] + im[k] * im[k]);
        pieces += 1;
        from += size / 2;
    }
    // On the grid the step is the one that was laid. Samples as they came have the mean step, without the few gaps: with times
    // rounded to milliseconds the usual step of 150 Hz is 7 ms, and 10 Hz was shown as 9.5 Hz.
    let rate = if gridded { 1. / step } else {
        let (n, sum) = pairs.windows(2).filter(|w| !odd(w)).fold((0usize, 0.), |a, w| (a.0 + 1, a.1 + (w[1].0 - w[0].0)));
        n as f64 / sum
    };
    let frequency: Vec<f64> = (0..=size / 2).map(|k| k as f64 * rate / size as f64).collect();
    let height: Vec<f64> = power.iter().map(|p| 2. * (p / pieces as f64).sqrt() / gain).collect();
    let mut usual = height.clone();
    let h = usual.len() / 2;
    let quiet = *usual.select_nth_unstable_by(h, f64::total_cmp).1;
    let mut peaks: Vec<(f64, f64)> = (2..height.len() - 1).filter(|k| height[*k] > height[k - 1] && height[*k] >= height[k + 1] && height[*k] > quiet * 6. && height[*k] > 0.).map(|k| {
        // The top lies between the bins, where a parabola through three of them has it.
        let (a, b, c) = (height[k - 1].max(1e-300).ln(), height[k].ln(), height[k + 1].max(1e-300).ln());
        let off = (0.5 * (a - c) / (a - 2. * b + c)).clamp(-0.5, 0.5);
        ((k as f64 + off) * rate / size as f64, (b - 0.25 * (a - c) * off).exp())
    }).collect();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    peaks.truncate(8);
    Ok(Spectrum { frequency, height, peaks, pieces, rate })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transform_and_back_is_the_same() {
        let x: Vec<f64> = (0..64).map(|i| ((i * 37 % 64) as f64).sin()).collect();
        let (mut re, mut im) = (x.clone(), vec![0.; 64]);
        fft(&mut re, &mut im);
        let energy: f64 = re.iter().zip(&im).map(|(a, b)| a * a + b * b).sum::<f64>() / 64.;
        assert!((energy - x.iter().map(|v| v * v).sum::<f64>()).abs() < 1e-9, "Parseval");
        im.iter_mut().for_each(|v| *v = -*v);
        fft(&mut re, &mut im);
        assert!(re.iter().zip(&x).all(|(a, b)| (a / 64. - b).abs() < 1e-12));
    }

    #[test]
    fn two_waves_are_found_with_their_heights() {
        let t: Vec<f64> = (0..20_000).map(|i| f64::from(i) * 0.001).collect();
        let v: Vec<f64> = t.iter().map(|t| 3. + 2. * (TAU * 50. * t).sin() + 0.25 * (TAU * 123.4 * t).cos()).collect();
        let s = spectrum(&t, &v).unwrap();
        assert!((s.rate - 1000.).abs() < 1e-6 && s.pieces > 4);
        assert!((s.peaks[0].0 - 50.).abs() < 0.05 && (s.peaks[0].1 - 2.).abs() < 0.05, "{:?}", s.peaks);
        assert!((s.peaks[1].0 - 123.4).abs() < 0.05 && (s.peaks[1].1 - 0.25).abs() < 0.02, "{:?}", s.peaks);
        // Every third sample missing, and it is still found.
        let (t, v): (Vec<f64>, Vec<f64>) = t.into_iter().zip(v).enumerate().filter(|(i, _)| i % 3 != 0).map(|(_, p)| p).unzip();
        assert!((spectrum(&t, &v).unwrap().peaks[0].0 - 50.).abs() < 0.1);
        assert!(spectrum(&t[..5], &v[..5]).is_err());
    }

    /// A pure tone sampled evenly, with the times written in whole milliseconds as a logger does. The rate is the one that it was
    /// sampled at, 8000 samples over their time, and the tone is where it was made.
    #[test]
    fn times_that_are_rounded_to_milliseconds_do_not_move_the_frequencies() {
        for (rate, tone) in [(60., 10.), (150., 10.), (300., 50.), (400., 50.)] {
            let t: Vec<f64> = (0..8000).map(|i| (f64::from(i) / rate * 1000.).round() / 1000.).collect();
            let v: Vec<f64> = (0..8000).map(|i| (TAU * tone * f64::from(i) / rate).sin()).collect();
            let s = spectrum(&t, &v).unwrap();
            assert!((s.rate / rate - 1.).abs() < 1e-3, "{rate}: {}", s.rate);
            assert!((s.peaks[0].0 - tone).abs() < 0.05, "{rate}: {:?}", s.peaks);
        }
        // One gap of ten seconds changes neither.
        let t: Vec<f64> = (0..8000).map(|i| (f64::from(i) / 150. * 1000.).round() / 1000. + if i < 4000 { 0. } else { 10. }).collect();
        let v: Vec<f64> = (0..8000).map(|i| (TAU * 10. * f64::from(i) / 150.).sin()).collect();
        assert!((spectrum(&t, &v).unwrap().rate / 150. - 1.).abs() < 1e-3);
    }
}
