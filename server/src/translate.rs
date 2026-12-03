use rubato::{
    Async, FixedAsync, Resampler, SincInterpolationParameters, SincInterpolationType,
    WindowFunction, audioadapter_buffers::owned::InterleavedOwned,
};
use serde::{Deserialize, Serialize};
use std::fmt;

use crate::error::E;

pub trait Translator {
    fn translate(&self, req: TranslationRequest) -> E<()>;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TranslationRequest {
    pub session_id: usize,
    pub sequence_number: usize,
    pub payload: Vec<f32>,
    pub lang: String,
    pub sample_rate: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct TranslationResponse {
    pub sequence_number: usize,
    pub translation: String,
    pub num_segments: i32,
    pub segment_number: i32,
    pub segment_start: i64,
    pub segment_end: i64,
    pub uuid: String,
}

impl fmt::Display for TranslationResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.translation)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct TranslationResponses(Vec<Option<Vec<Option<TranslationResponse>>>>);

impl TranslationResponses {
    pub fn new() -> Self {
        Self(vec![])
    }

    pub fn new_from_string(s: String, u: String) -> Self {
        Self(vec![Some(vec![Some(TranslationResponse {
            sequence_number: 0,
            translation: s,
            num_segments: 1,
            segment_number: 0,
            segment_start: 0,
            segment_end: 1,
            uuid: u,
        })])])
    }

    pub fn add_translation(&mut self, response: &TranslationResponse) -> E<()> {
        let sequence_number = response.sequence_number;
        let segment_number = response.segment_number as usize;
        if self.0.len() < sequence_number + 1 {
            log::debug!(
                "Extending translation vector to {} length",
                sequence_number + 1
            );
            self.0.resize(sequence_number + 1, None);
        }
        let mut segments = match &self.0[sequence_number] {
            Some(x) => x.clone(),
            None => vec![],
        };
        log::debug!("segments: {:?}", segments);
        if segments.len() < segment_number + 1 {
            segments.resize(segment_number + 1, None);
            log::debug!("Extending segments vector to {} length", segment_number + 1);
        }
        segments[segment_number] = Some(response.clone());
        self.0[sequence_number] = Some(segments);
        Ok(())
    }

    pub fn translation_count(&self) -> E<usize> {
        let count = self.0.iter().filter(|x| !x.is_none()).count();
        Ok(count)
    }
}

impl fmt::Display for TranslationResponses {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut result = String::new();

        for responses in self.0.iter() {
            match responses {
                Some(sequences) => {
                    for sequence in sequences.iter() {
                        match sequence {
                            Some(x) => result.push_str(&x.translation),
                            None => result.push_str(" ... "),
                        }
                    }
                }
                None => result.push_str(" .... "),
            }
        }
        f.write_str(&result)
    }
}

pub const SEND_SAMPLE_MINIMUM_TIME_SECONDS: usize = 15;
pub const SILENCE_TIME_MILLISECONDS: usize = 200;
pub const SILENCE_AMPLITUDE_THRESHOLD: f32 = 0.005;

/**
 * does what is says.
 */
pub fn resample(audio_data: &[f32], from_rate: f64) -> Vec<f32> {
    let parameters = SincInterpolationParameters::new(256, WindowFunction::BlackmanHarris2)
        .f_cutoff(0.95)
        .oversampling_factor(256)
        .interpolation(SincInterpolationType::Linear);
    let mut resampler = Async::<f32>::new_sinc(
        16000_f64 / from_rate,
        1.0,
        &parameters,
        audio_data.len(),
        1,
        FixedAsync::Input,
    )
    .unwrap(); // TODO: handle properly

    let input =
        InterleavedOwned::<f32>::new_from(audio_data.to_owned(), 1, audio_data.len()).unwrap();
    let output = resampler
        .process_all(&input, audio_data.len(), None)
        .unwrap();
    output.take_data()
}

/**
 * detect silence. Firstly, only check 1/10 of requests, and only when
 * there are enough samples. Then take the last
 * SILENCE_TIME_MILLISECONDS and see if their average amplitude is
 * under SILENCE_AMPLITUDE_THRESHOLD. Return the buffer before the
 * pivot, and the part after to be retained for later processing TODO:
 * optimise!
 */
#[inline(always)]
pub fn find_silence(buffer: &[f32], sample_rate: u32) -> Option<usize> {
    let min_samples: usize = SEND_SAMPLE_MINIMUM_TIME_SECONDS * sample_rate as usize;
    let len = buffer.len();
    if len < min_samples {
        return None;
    }

    let mut total = 0f32;
    let silence_window: usize = sample_rate as usize * SILENCE_TIME_MILLISECONDS / 1000;
    let mut idx = min_samples;
    let mut num_samples: usize = 1;
    while idx < len {
        let sample = buffer[idx].abs();
        idx += 1;
        total += sample;
        let avg = total / num_samples as f32;
        num_samples += 1;
        if avg > (2.0 * SILENCE_AMPLITUDE_THRESHOLD) {
            // some hysteresis
            total = sample;
            num_samples = 1;
        } else if avg <= SILENCE_AMPLITUDE_THRESHOLD && num_samples > silence_window {
            return Some(idx - (silence_window / 2));
            // return the point in the middle of the silence, so the next sample
            // can ramp up slow.
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(seq: usize, seg: usize, num: usize, text: &str) -> TranslationResponse {
        TranslationResponse {
            sequence_number: seq,
            translation: text.to_string(),
            num_segments: num as i32,
            segment_number: seg as i32,
            segment_start: 0,
            segment_end: 1,
            uuid: "test".to_string(),
        }
    }

    #[test]
    fn find_silence_returns_none_for_short_buffers() {
        let sample_rate = 8000;
        let buffer = vec![0.0; (SEND_SAMPLE_MINIMUM_TIME_SECONDS * sample_rate as usize) - 1];
        assert_eq!(find_silence(&buffer, sample_rate), None);
    }

    #[test]
    fn find_silence_returns_none_for_loud_buffer() {
        let sample_rate = 8000;
        let min_samples = SEND_SAMPLE_MINIMUM_TIME_SECONDS * sample_rate as usize;
        // constant loud signal never drops below the silence threshold
        let buffer = vec![1.0; min_samples + 1000];
        assert_eq!(find_silence(&buffer, sample_rate), None);
    }

    #[test]
    fn find_silence_detects_silence_in_all_silent_buffer() {
        let sample_rate = 8000;
        let min_samples = SEND_SAMPLE_MINIMUM_TIME_SECONDS * sample_rate as usize;
        let silence_window = sample_rate as usize * SILENCE_TIME_MILLISECONDS / 1000;
        let buffer = vec![0.0; min_samples + silence_window + 1];
        let pivot = find_silence(&buffer, sample_rate).expect("expected silence");
        // pivot must be inside the silent stretch, past the minimum
        assert!(pivot >= min_samples);
        assert!(pivot < min_samples + silence_window);
        // it returns the middle of the silence window
        assert_eq!(pivot, min_samples + silence_window / 2);
    }

    #[test]
    fn find_silence_detects_silence_after_loud_section() {
        let sample_rate = 8000;
        let min_samples = SEND_SAMPLE_MINIMUM_TIME_SECONDS * sample_rate as usize;
        let silence_window = sample_rate as usize * SILENCE_TIME_MILLISECONDS / 1000;
        let mut buffer = vec![1.0; min_samples + 5000];
        buffer.extend(vec![0.0; silence_window + 1]);
        let pivot = find_silence(&buffer, sample_rate).expect("expected silence");
        assert!(pivot >= min_samples);
        assert!(pivot < buffer.len());
    }

    #[test]
    fn translation_responses_add_and_count() {
        let mut responses = TranslationResponses::new();
        assert_eq!(responses.translation_count().unwrap(), 0);
        responses
            .add_translation(&response(0, 0, 1, "hello"))
            .unwrap();
        assert_eq!(responses.translation_count().unwrap(), 1);
        // adding a later sequence number extends the outer vector
        responses
            .add_translation(&response(2, 0, 1, "world"))
            .unwrap();
        assert_eq!(responses.translation_count().unwrap(), 2);
        // the gap between sequences is left as None
        assert_eq!(responses.0.len(), 3);
    }

    #[test]
    fn translation_responses_to_string_joins_translations() {
        let mut responses = TranslationResponses::new();
        responses
            .add_translation(&response(0, 0, 2, "hello"))
            .unwrap();
        responses
            .add_translation(&response(0, 1, 2, "world"))
            .unwrap();
        assert_eq!(responses.to_string(), "helloworld");
    }

    #[test]
    fn translation_responses_to_string_marks_missing_segments() {
        let mut responses = TranslationResponses::new();
        // fill only segment 1 of a 2-segment response, leaving segment 0 empty
        responses
            .add_translation(&response(0, 1, 2, "world"))
            .unwrap();
        assert_eq!(responses.to_string(), " ... world");
    }

    #[test]
    fn resample_returns_data_at_same_rate() {
        // 1 second of a sine wave at 16kHz
        let data: Vec<f32> = (0..16000).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
        let out = resample(&data, 16000.0);
        assert!(!out.is_empty());
        // same-rate resampling should preserve the signal (not all zeros)
        assert!(out.iter().any(|&x| x.abs() > 1e-3));
        // and roughly preserve length
        assert!(out.len() >= data.len());
        assert!(out.len() <= data.len() + 64);
    }

    #[test]
    fn resample_from_8k_to_16k_doubles_length() {
        // 1 second of a sine wave at 8kHz
        let data: Vec<f32> = (0..8000).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
        let out = resample(&data, 8000.0);
        assert!(!out.is_empty());
        assert!(out.iter().any(|&x| x.abs() > 1e-3));
        // 8k -> 16k should roughly double the number of samples
        assert!(out.len() >= data.len() * 2);
        assert!(out.len() <= data.len() * 2 + 64);
    }
}
