//! The Opus decoder symphonia does not have: its 0.5 release has no Opus codec, and the best
//! streams of YouTube Music (itag 251 for everyone, 774 for Premium) are Opus in WebM.
//!
//! The mkv demuxer already recognizes those streams; this is only the codec, over the pure-Rust
//! `opus-pure` decoder.

use symphonia::core::{
    audio::{AsAudioBufferRef, AudioBuffer, AudioBufferRef, Channels, Signal, SignalSpec},
    codecs::{
        CODEC_TYPE_OPUS, CodecDescriptor, CodecParameters, Decoder, DecoderOptions, FinalizeResult,
    },
    errors::{Error as SymphoniaError, Result},
    formats::Packet,
};

/// Opus always decodes at 48 kHz, whatever rate the encoder was given.
const RATE: u32 = 48_000;
/// The `OpusHead` of the `CodecPrivate` of a WebM stream.
const HEAD_LEN: usize = 19;

pub struct OpusDecoder {
    params: CodecParameters,
    decoder: opus_pure::OpusDecoder,
    spec: SignalSpec,
    /// Samples at the front that are the encoder's delay, dropped as they come.
    pre_skip: u64,
    head_skip: u64,
    pcm: Vec<f32>,
    buffer: AudioBuffer<f32>,
}

/// The channels and pre-skip of an `OpusHead`, and 2 channels when there is none.
fn head(extra: Option<&[u8]>) -> (u32, u64) {
    match extra {
        Some(head) if head.len() >= HEAD_LEN && &head[..8] == b"OpusHead" => {
            let channels = u32::from(head[9]).clamp(1, 2);
            let pre_skip = u64::from(u16::from_le_bytes([head[10], head[11]]));
            (channels, pre_skip)
        }
        _ => (2, 0),
    }
}

impl OpusDecoder {
    pub fn new(params: &CodecParameters) -> Result<Self> {
        let (channels, pre_skip) = head(params.extra_data.as_deref());
        let spec = SignalSpec::new(
            RATE,
            if channels == 1 {
                Channels::FRONT_LEFT
            } else {
                Channels::FRONT_LEFT | Channels::FRONT_RIGHT
            },
        );
        let decoder = opus_pure::OpusDecoder::new(RATE as i32, channels as usize)
            .map_err(|_| SymphoniaError::Unsupported("opus: no decoder"))?;
        Ok(Self {
            params: params.clone(),
            decoder,
            spec,
            pre_skip,
            head_skip: pre_skip,
            pcm: vec![0.0; opus_pure::MAX_PACKET_SAMPLES * channels as usize],
            buffer: AudioBuffer::new(opus_pure::MAX_PACKET_SAMPLES as u64, spec),
        })
    }
}

impl Decoder for OpusDecoder {
    fn try_new(params: &CodecParameters, _options: &DecoderOptions) -> Result<Self>
    where
        Self: Sized,
    {
        Self::new(params)
    }

    fn supported_codecs() -> &'static [CodecDescriptor]
    where
        Self: Sized,
    {
        &[CodecDescriptor {
            codec: CODEC_TYPE_OPUS,
            short_name: "opus",
            long_name: "Opus",
            inst_func: |params, options| {
                Self::try_new(params, options).map(|decoder| Box::new(decoder) as Box<dyn Decoder>)
            },
        }]
    }

    fn reset(&mut self) {
        let _ = self.decoder.reset_state();
        self.pre_skip = self.head_skip;
    }

    fn codec_params(&self) -> &CodecParameters {
        &self.params
    }

    fn decode(&mut self, packet: &Packet) -> Result<AudioBufferRef<'_>> {
        let channels = self.spec.channels.count();
        let decoded = self
            .decoder
            .decode(
                packet.data.as_ref(),
                opus_pure::MAX_PACKET_SAMPLES,
                &mut self.pcm,
            )
            .map_err(|_| SymphoniaError::DecodeError("opus: bad packet"))?;
        let skip = self.pre_skip.min(decoded as u64) as usize;
        self.pre_skip -= skip as u64;
        let frames = decoded - skip;
        self.buffer.clear();
        self.buffer.render_reserved(Some(frames));
        for channel in 0..channels {
            let plane = self.buffer.chan_mut(channel);
            for (frame, sample) in plane.iter_mut().enumerate() {
                *sample = self.pcm[(skip + frame) * channels + channel];
            }
        }
        Ok(self.buffer.as_audio_buffer_ref())
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult { verify_ok: None }
    }

    fn last_decoded(&self) -> AudioBufferRef<'_> {
        self.buffer.as_audio_buffer_ref()
    }
}

#[cfg(test)]
mod tests {
    use symphonia::core::codecs::CodecParameters;

    use super::*;

    #[test]
    fn decodes_a_packet_and_drops_the_encoder_delay() {
        let mut encoder =
            opus_pure::OpusEncoder::new(RATE as i32, 2, opus_pure::Application::Audio).unwrap();
        let pre_skip = encoder.lookahead();
        let mut packet = vec![0u8; opus_pure::MAX_PACKET_BYTES];
        let samples: Vec<f32> = (0..960 * 2)
            .map(|i| ((i / 2) as f32 * 0.01).sin() * 0.5)
            .collect();
        let len = encoder.encode(&samples, 960, &mut packet).unwrap();

        let mut head = Vec::from(&b"OpusHead"[..]);
        head.push(1);
        head.push(2);
        head.extend_from_slice(&(pre_skip as u16).to_le_bytes());
        head.extend_from_slice(&RATE.to_le_bytes());
        head.extend_from_slice(&0i16.to_le_bytes());
        head.push(0);

        let mut params = CodecParameters::new();
        params.codec = CODEC_TYPE_OPUS;
        params.sample_rate = Some(RATE);
        params.extra_data = Some(head.into_boxed_slice());
        let mut decoder = OpusDecoder::new(&params).unwrap();
        let packet = Packet::new_from_boxed_slice(0, 0, 0, packet[..len].into());
        let frames = decoder.decode(&packet).unwrap().frames();
        assert_eq!(frames + pre_skip as usize, 960);
        assert_eq!(decoder.spec.channels.count(), 2);
    }
}
