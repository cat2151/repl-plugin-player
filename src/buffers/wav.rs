//! WAV bytes to and from planar float samples.
use std::io::Cursor;

pub(crate) struct Audio {
    pub rate: u32,
    /// One vector per channel, all the same length.
    pub channels: Vec<Vec<f32>>,
}

impl Audio {
    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }
}

/// 32-bit float WAV of `channels` from `start` up to `end` frames.
pub(crate) fn encode(audio: &Audio, start: usize, end: usize) -> Result<Vec<u8>, String> {
    let spec = hound::WavSpec {
        channels: u16::try_from(audio.channels.len()).map_err(|e| e.to_string())?,
        sample_rate: audio.rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut output = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut output, spec).map_err(|e| e.to_string())?;
    for frame in start..end {
        for channel in &audio.channels {
            writer
                .write_sample(channel[frame])
                .map_err(|e| e.to_string())?;
        }
    }
    writer.finalize().map_err(|e| e.to_string())?;
    Ok(output.into_inner())
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Audio, String> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>(),
        hound::SampleFormat::Int => {
            let scale = (1_i64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|s| s as f32 / scale))
                .collect::<Result<_, _>>()
        }
    }
    .map_err(|e| e.to_string())?;
    let count = usize::from(spec.channels.max(1));
    let channels = (0..count)
        .map(|c| interleaved.iter().skip(c).step_by(count).copied().collect())
        .collect();
    Ok(Audio {
        rate: spec.sample_rate,
        channels,
    })
}
