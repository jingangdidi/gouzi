use std::collections::HashMap;
use std::path::Path;

use base64::{engine::general_purpose, Engine as _};
use hound::{
    WavSpec,
    WavReader,
    WavWriter,
    SampleFormat,
};
use rubato::{Resampler, FftFixedInOut};
use tracing::{event, Level};

use voice_clone_lib::error::MyError;

use crate::{
    parse_paras::PARAS,
    //error::MyError,
};

/// audio to base64
pub fn audio_to_base64(audio_data: &[u8]) -> String {
    general_purpose::STANDARD.encode(audio_data)
}

/// base64 to audio
pub fn base64_to_audio(b64: &str) -> Result<Vec<u8>, MyError> {
    general_purpose::STANDARD.decode(b64).map_err(|e| MyError::Base64DecodeError{error: e})
}

/// resample audio from source_sr to target_sr
pub fn resample_audio(samples: &[i16], source_sr: u32, target_sr: u32) -> Result<Vec<i16>, MyError> {
    if source_sr == target_sr {
        return Ok(samples.to_vec());
    }

    // i16 to f64
    let f64_samples: Vec<f64> = samples.iter().map(|&s| s as f64 / i16::MAX as f64).collect();

    // create a new resampler
    // sample_rate_input:  Input sample rate, must be > 0
    // sample_rate_output: Output sample rate, must be > 0
    // chunk_size_in:      desired length of input data in frames, actual value may be different
    // nbr_channels:       number of channels in input/output
    let mut resampler = FftFixedInOut::new(source_sr as usize, target_sr as usize, 1024, 1).map_err(|e| MyError::CreateResamplerError{error: e})?;

    // run resampler
    let resampled_f64 = resampler.process(&[f64_samples], None).map_err(|e| MyError::RunResamplerError{error: e})?;

    // f64 tp i16
    let resampled_i16: Vec<i16> = resampled_f64[0].iter().map(|&s| (s.clamp(-1.0, 1.0) * i16::MAX as f64) as i16).collect();

    Ok(resampled_i16)
}

// read wav file
fn read_wav_samples(path: &Path) -> Result<(Vec<i16>, u32), MyError> {
    let mut reader = WavReader::open(path).map_err(|e| MyError::WavError{error: e})?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.sample_format != SampleFormat::Int || spec.bits_per_sample != 16 {
        return Err(MyError::OtherError{info: format!("input WAV file {} must be mono, 16-bit PCM", path.display())});
    }
    let samples: Vec<i16> = reader.samples::<i16>().map(|s| s.unwrap_or(0)).collect();
    Ok((samples, spec.sample_rate))
}

// save wav file
fn write_wav_samples(uuid: &str, samples: &[i16], sample_rate: u32, voice_cloned: bool) -> Result<(), MyError> {
    let spec = WavSpec {
        channels: 1,
        sample_rate: sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let file_path = format!("{}/{}/all_in_one{}.wav", PARAS.outpath, uuid, if voice_cloned { "_voice_clone" } else { "" });
    let mut writer = WavWriter::create(&file_path, spec).map_err(|e| MyError::WavError{error: e})?;
    for &sample in samples.iter() {
        writer.write_sample(sample).map_err(|e| MyError::WavError{error: e})?;
    }
    writer.finalize().map_err(|e| MyError::WavError{error: e})?;
    Ok(())
}

/// merge wav audio, with 1 second silence audio interval between each other
pub fn merge_user_assistant_wav(uuid: &str, num: usize) -> Result<(), MyError> {
    // read wav files
    let mut all_samples: HashMap<usize, Vec<Option<Vec<i16>>>> = HashMap::new(); // key: order id, value: Vec<user-number.wav, assistant-number.wav, assistant_voice_clone-number.wav>
    let mut voice_num1: [usize; 2] = [0, 0]; // [user voice number, assistant voice number]
    let mut voice_num2: [usize; 2] = [0, 0]; // [user voice number, assistant cloned voice number]
    let mut total_samples_length1: usize = 0;
    let mut total_samples_length2: usize = 0;
    let mut sample_rate: u32 = 0;
    for i in 1..=num {
        let mut tmp_data = Vec::with_capacity(num);
        for (idx, role) in ["user", "assistant", "assistant_voice_clone"].iter().enumerate() {
            let file_name = format!("{}/{}/{}-{}.wav", PARAS.outpath, uuid, role, i);
            let file_path = Path::new(&file_name);
            if file_path.exists() && file_path.is_file() {
                let (samples, sr) = read_wav_samples(file_path)?;
                if sample_rate == 0 {
                    sample_rate = sr;
                } else if sample_rate != sr {
                    event!(Level::WARN, "{} sample rate != {}, ignore merging this file", file_name, sample_rate);
                    continue
                }
                if idx == 0 {
                    voice_num1[0] += 1;
                    voice_num2[0] += 1;
                    total_samples_length1 += samples.len();
                    total_samples_length2 += samples.len();
                } else if idx == 1 {
                    voice_num1[1] += 1;
                    total_samples_length1 += samples.len();
                } else if idx == 2 {
                    voice_num2[1] += 1;
                    total_samples_length2 += samples.len();
                }
                tmp_data[idx] = Some(samples);
            } else {
                event!(Level::WARN, "missing {} when merging wav files", file_name);
            }
        }
        all_samples.insert(i, tmp_data);
    }

    // one second silence audio
    let silence = vec![0i16; sample_rate as usize];

    // merge raw audio
    let all_audio_num_1 = voice_num1[0] + voice_num1[1] - 1;
    total_samples_length1 += all_audio_num_1 * sample_rate as usize;
    let mut final_samples = Vec::with_capacity(total_samples_length1);
    for i in 1..=num {
        if let Some(data) = all_samples.get(&i) {
            for j in [0, 1] { // user and assistant
                if let Some(samples) = &data[j] {
                    final_samples.extend(samples);
                    if i != all_audio_num_1 {
                        final_samples.extend(&silence);
                    }
                }
            }
        }
    }
    // save merged wav file
    write_wav_samples(uuid, &final_samples, sample_rate, false)?;

    // merge voice cloned audio
    if voice_num2[1] > 0 {
        let all_audio_num_2 = voice_num2[0] + voice_num2[1] - 1;
        total_samples_length2 += all_audio_num_2 * sample_rate as usize;
        let mut final_samples = Vec::with_capacity(total_samples_length2);
        for i in 1..=num {
            if let Some(data) = all_samples.get(&i) {
                for j in [0, 2] { // user and voice cloned assistant
                    if let Some(samples) = &data[j] {
                        final_samples.extend(samples);
                        if i != all_audio_num_2 {
                            final_samples.extend(&silence);
                        }
                    }
                }
            }
        }
        // save merged wav file
        write_wav_samples(uuid, &final_samples, sample_rate, true)?;
    }

    Ok(())
}
