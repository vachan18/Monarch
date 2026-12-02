//! Alert chimes synthesized as small WAV files, so Monarch ships no audio assets and each
//! priority has a recognizable sound. Volume is applied by the player, not baked in.

use crate::model::Priority;

pub const SAMPLE_RATE: u32 = 22_050;
/// Peak amplitude as a fraction of full scale; leaves headroom so tones never clip.
const PEAK: f64 = 0.45;
const ATTACK_SECONDS: f64 = 0.008;
const GAP_SECONDS: f64 = 0.04;

/// One note: frequency in Hz and duration in seconds.
type Note = (f64, f64);

const SOFT: &[Note] = &[(784.0, 0.16)]; // G5
const HIGH: &[Note] = &[(659.25, 0.13), (987.77, 0.2)]; // E5 → B5
const CRITICAL: &[Note] = &[
    (987.77, 0.12),
    (783.99, 0.12),
    (987.77, 0.12),
    (1318.5, 0.22),
];

fn notes(priority: Priority) -> &'static [Note] {
    match priority {
        Priority::Low | Priority::Normal => SOFT,
        Priority::High => HIGH,
        Priority::Critical => CRITICAL,
    }
}

/// A complete 16-bit mono PCM WAV file for `priority`.
#[must_use]
pub fn wav(priority: Priority) -> Vec<u8> {
    let samples = synthesize(notes(priority));
    encode_wav(&samples)
}

fn synthesize(notes: &[Note]) -> Vec<i16> {
    let rate = f64::from(SAMPLE_RATE);
    let mut samples = Vec::new();
    for (index, &(frequency, duration)) in notes.iter().enumerate() {
        if index > 0 {
            samples.extend(std::iter::repeat_n(0, (GAP_SECONDS * rate) as usize));
        }
        let count = (duration * rate) as usize;
        for n in 0..count {
            let t = n as f64 / rate;
            // Short linear attack, then exponential decay to near silence at the end.
            let attack = (t / ATTACK_SECONDS).min(1.0);
            let decay = (-5.0 * t / duration).exp();
            // A quiet octave harmonic makes the tone bell-like rather than a pure beep.
            let phase = 2.0 * std::f64::consts::PI * frequency * t;
            let wave = 0.8 * phase.sin() + 0.2 * (2.0 * phase).sin();
            let value = PEAK * attack * decay * wave * f64::from(i16::MAX);
            samples.push(
                value
                    .round()
                    .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16,
            );
        }
    }
    samples
}

fn encode_wav(samples: &[i16]) -> Vec<u8> {
    const CHANNELS: u16 = 1;
    const BITS: u16 = 16;
    let block_align = CHANNELS * BITS / 8;
    let byte_rate = SAMPLE_RATE * u32::from(block_align);
    let data_len = u32::try_from(samples.len() * 2).unwrap_or(u32::MAX);

    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&CHANNELS.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&BITS.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
    }

    #[test]
    fn produces_a_valid_wav_header() {
        let wav = wav(Priority::High);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32_at(&wav, 4) as usize, wav.len() - 8);
        assert_eq!(u32_at(&wav, 24), SAMPLE_RATE);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32_at(&wav, 40) as usize, wav.len() - 44);
    }

    #[test]
    fn chimes_are_short_distinct_and_never_clip() {
        let lengths: Vec<_> = Priority::ALL.iter().map(|p| wav(*p).len()).collect();
        assert_eq!(
            lengths[0], lengths[1],
            "low and normal share the soft chime"
        );
        assert!(lengths[1] < lengths[2] && lengths[2] < lengths[3]);
        for priority in Priority::ALL {
            let wav = wav(priority);
            let seconds = (wav.len() - 44) as f64 / 2.0 / f64::from(SAMPLE_RATE);
            assert!(seconds < 1.0, "{priority:?} chime is {seconds}s");
            let peak = wav[44..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b).unsigned_abs())
                .max()
                .expect("samples");
            assert!(peak > 1_000, "audible");
            assert!(
                f64::from(peak) <= PEAK * f64::from(i16::MAX) + 1.0,
                "headroom"
            );
        }
    }
}
