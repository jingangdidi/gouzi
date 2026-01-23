pub mod parse_paras;
pub mod history;
pub mod llm;
pub mod ctrlc;
pub mod voice;
pub mod utils;
pub mod simple_vad;

use std::fs::File;
use std::io::{Cursor, Write};
#[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
use std::path::PathBuf;
#[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
use std::process::exit;
use std::sync::mpsc::Receiver;

use chrono::Local;
use hound::{
    WavSpec,
    WavWriter,
    SampleFormat,
};
use openai_dive::v1::{
    api::Client,
    resources::{
        chat::{
            ChatCompletionParametersBuilder,
            ChatCompletionResponseFormat,
            ChatMessage,
            ChatMessageContent,
            ChatMessageContentPart,
            ChatCompletionStreamOptions,
            Modality,
            ChatMessageAudioContentPart,
            AudioParameters,
            AudioFormat,
            InputAudioData,
        },
        shared::ReasoningEffort,
    },
};
use rodio::{Decoder, OutputStreamBuilder, Sink};
use tokio::sync::mpsc::channel;
use tracing::{event, Level};
use uuid::Uuid;
use voice_clone_lib::error::MyError;
#[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
use voice_clone_lib::voice::convert_voice;

use crate::{
    history::{
        insert_message,
        get_messages,
        DataType,
        get_audio_msg_num,
        load_or_init,
    },
    parse_paras::PARAS,
    llm::for_chat::use_stream,
    utils::{
        audio_to_base64,
        base64_to_audio,
        resample_audio,
    },
    simple_vad::voice_activity_detector::split_audio_data_vad,
    voice::start_audio_capture,
    //error::MyError,
};

/// chat by audio
pub async fn chat(rx_break: Receiver<bool>) -> Result<(), MyError> {
    // init client
    let (default_model_api_key, default_model_endpoint, default_model_cot) = PARAS.config_para.get_default_model()?;
    let mut client = Client::new(default_model_api_key.clone());
    client.set_base_url(&default_model_endpoint);
  
    // prepare parameters
    let mut para_builder = ChatCompletionParametersBuilder::default();
    para_builder.model(PARAS.config_para.default_model.clone());
    para_builder.response_format(ChatCompletionResponseFormat::Text);
    para_builder.modalities(vec![Modality::Text, Modality::Audio]);
    para_builder.audio(AudioParameters {
        voice: PARAS.voice.clone(), // change Enum to String, https://docs.rs/openai_dive/1.1.0/openai_dive/v1/resources/chat/enum.Voice.html
        format: AudioFormat::Wav, // Wav, Mp3, Flac, Opus, Pcm16
    });
    para_builder.stream(true);
    // when set stream_options, it contains a null value except for the last chunk which contains the token usage statistics for the entire request.
    para_builder.stream_options(ChatCompletionStreamOptions{include_usage: Some(true), continuous_usage_stats: None});
    if default_model_cot { // effort
        para_builder.reasoning_effort(ReasoningEffort::Low); // Low, Medium, High
    }
    /*
    para_builder.temperature(temp);
    para_builder.top_p(top_p);
    */

    // Base64 encoded audio data
    let mut input_audio_data: String;
    // uuid
    let mut uuid: String = match &PARAS.uuid {
        Some(u) => u.clone(),
        None => Uuid::new_v4().to_string(),
    };
    // time
    let mut current_time: String;
    // insert prompt message
    if let Some(p) = &PARAS.prompt {
        let message = ChatMessage::User{
            content: ChatMessageContent::Text(p.clone()),
            name: None,
        };
        current_time = Local::now().format("%Y-%m-%d %H:%M:%S").to_string(); // 2024-10-21 16:35:47
        insert_message(&uuid, message, current_time, DataType::Text(p.clone()), true);
    } else {
        load_or_init(&uuid);
    };

    // 2. init audio output stream
    let stream_handle = OutputStreamBuilder::open_default_stream().map_err(|e| MyError::AudioStreamError{error: e})?;
    let sink = Sink::connect_new(stream_handle.mixer());

    // query number
    let mut num = 1;

    // channel for audio data from mcrophone
    let (tx, mut rx) = channel::<Vec<f32>>(100);

    // channel for start/stop receive input audio
    let (tx_start, rx_start) = channel::<bool>(10);
    let _ = tx_start.try_send(true);

    // start audio capture
    let (_stream, sample_rate, channels) = start_audio_capture(tx, rx_start).await?;
    let max_sample_rate = std::cmp::max(sample_rate, 24000);

    // channel for send audio data to voice clone
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    let (tx_clone, rx_clone) = channel::<(Vec<f32>, PathBuf)>(100);
    // channel for receive cloned audio data from voice clone
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    let (tx_cloned, mut rx_cloned) = channel::<Vec<f32>>(100);
    // voice clone
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    let source_audio_file = PathBuf::from(&format!("./source_voice/{}.wav", PARAS.voice.replace(" ", "+")));
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    let tmp_tone_file = PARAS.tone.clone();
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    let tmp_model = PARAS.model.clone();
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    tokio::spawn(async move {
        if let Some(tone) = tmp_tone_file {
            if let Some((tmp_voice_clone_config, tmp_voice_clone_ckpt)) = tmp_model {
                if let Err(e) = convert_voice(rx_clone, tx_cloned, max_sample_rate, &tone, &tmp_voice_clone_config, &tmp_voice_clone_ckpt).await {
                    event!(Level::ERROR, "{}", e);
                    exit(1);
                }
            }
        }
    });
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    let mut audio_data_f32_clone1: Vec<f32> = Vec::new();
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    let mut audio_data_f32_clone2: Vec<f32> = Vec::new();
    // voice clone frame length
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    let clone_length = (3 * sample_rate) as usize; // 3 second frames length

    /*
    let sample_rate_f32 = sample_rate as f32;
    let chunk_duration_ms = 1000.0; // duration 1000ms
    let target_samples_per_chunk = (sample_rate_f32 * chunk_duration_ms / 1000.0) as usize;
    */
    let mut audio_data_f32_buffer: Vec<f32> = Vec::new();
    let mut audio_data_f32_norm: Vec<f32>;
    let mut audio_data_f32_trim: Vec<f32> = Vec::new();

    // silence frame
    let silence_length = (2 * sample_rate) as usize; // 2 second frames length
    let half_silence_length = silence_length / 2;

    // receive user audio, convert to base64, send requenst to api
    while let Some(audio_chunk) = rx.recv().await {
        if let Ok(break_loop) = rx_break.try_recv() {
            if break_loop {
                break
            }
        }
        // waiting user audio data
        println!("audio_chunk {}, {}, {}", audio_chunk.len(), silence_length, audio_data_f32_buffer.len());
        audio_data_f32_buffer.extend(
            if channels == 2 { // convert to mono
                audio_chunk.chunks_exact(2).map(|pair| (pair[0] + pair[1]) / 2.0).collect()
            } else {
                audio_chunk
            }
        );

        // normalize audio data
        let for_norm = f32::max(audio_data_f32_buffer.iter().map(|x| x.abs()).max_by(|a, b| a.partial_cmp(b).unwrap()).unwrap(), 0.1);
        audio_data_f32_norm = audio_data_f32_buffer.iter().map(|x| x / for_norm).collect();

        // activity start and end index
        let segments: Vec<(usize, usize)> = split_audio_data_vad(audio_data_f32_norm, sample_rate, false)?; // Vec<(start, end)>

        // find silence
        match segments.last() {
            Some((_, end)) => {
                println!("buffer length: {}, segments: {:?}", audio_data_f32_buffer.len(), segments);
                if audio_data_f32_buffer.len() - end > silence_length {
                    //let _ = tx_start.try_send(false);
                    println!("sum: {}", segments.iter().fold(0, |acc, x| acc + x.1 - x.0));
                    if segments.iter().fold(0, |acc, x| acc + x.1 - x.0) > 5000 {
                        let _ = tx_start.try_send(false);
                        audio_data_f32_trim = audio_data_f32_buffer[segments[0].0..(*end+half_silence_length)].to_vec();
                    } else {
                        audio_data_f32_buffer.drain(0..*end);
                    }
                    //audio_data_f32_trim = audio_data_f32_buffer[segments[0].0..(*end+half_silence_length)].to_vec();
                //} else if audio_data_f32_buffer.len() - end > half_silence_length && segments.iter().fold(0, |acc, x| acc + x.1 - x.0) < half_silence_length {
                //    audio_data_f32_buffer.drain(0..*end);
                }
            },
            None => {
                if audio_data_f32_buffer.len() > silence_length {
                    audio_data_f32_buffer.drain(0..half_silence_length);
                }
                //audio_data_f32_buffer.clear();
                continue
            },
        }

        if !audio_data_f32_trim.is_empty() {
            // start receive new input audio
            println!("audio_data_f32_buffer: {}", audio_data_f32_buffer.len());
            println!("audio_data_f32_trim: {}", audio_data_f32_trim.len());

            // Vec<f32> audio data to pcm Vec<i16>
            let pcm_data_i16: Vec<i16> = {
                let pcm_data_i16: Vec<i16> = audio_data_f32_trim.iter().map(|&s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).collect();
                if sample_rate < 24000 {
                    // resample sample_rate to 24000
                    resample_audio(&pcm_data_i16, sample_rate, 24000)?
                } else {
                    pcm_data_i16
                }
            };

            // pcm Vec<i16> to wav Vec<u8>
            let mut wav_buffer = Vec::new();
            {
                let mut cursor = Cursor::new(&mut wav_buffer);
                let spec = WavSpec {
                    channels: 1,
                    sample_rate: max_sample_rate,
                    bits_per_sample: 16,
                    sample_format: SampleFormat::Int,
                };
                let mut writer = WavWriter::new(&mut cursor, spec).map_err(|e| MyError::WavError{error: e})?;
                for sample in pcm_data_i16 {
                    writer.write_sample(sample).map_err(|e| MyError::WavError{error: e})?;
                }
                writer.finalize().map_err(|e| MyError::WavError{error: e})?;
            }

            // write to wav file
            let file_path = format!("{}/{}/user-{}.wav", PARAS.outpath, &uuid, get_audio_msg_num(&uuid, true)+1);
            let mut wav_file = File::create(&file_path)?;
            wav_file.write_all(&wav_buffer)?;

            // encode wav Vec<u8> to base64, send to llm
            input_audio_data = format!("data:;base64,{}", audio_to_base64(&wav_buffer));

            // clear vec, waiting next input audio
            audio_data_f32_buffer.clear();
            audio_data_f32_trim.clear();

            // play user audio
            if PARAS.play_user_audio {
                let cursor = Cursor::new(wav_buffer);
                // Converts a `Cursor` into a `Decoder`
                // https://docs.rs/rodio/latest/src/rodio/decoder/mod.rs.html#327
                let source = Decoder::try_from(cursor).map_err(|e| MyError::AudioDecoderError{error: e})?;
                sink.append(source);
                // The sound plays in a separate thread. This call will block the current thread until the sink has finished playing all its queued sounds.
                //sink.sleep_until_end();
            }
            //break;

            // create new ChatMessage
            // https://docs.rs/openai_dive/1.1.0/openai_dive/v1/resources/chat/enum.ChatMessage.html
            let message = ChatMessage::User {
                content: ChatMessageContent::ContentPart(vec![ChatMessageContentPart::Audio(ChatMessageAudioContentPart {
                    r#type: "input_audio".to_string(),
                    input_audio: InputAudioData {
                        data: input_audio_data.clone(), // Base64 encoded audio data
                        format: "wav".to_string(), // The format of the encoded audio data. Currently supports "wav" and "mp3".
                    },
                })]),
                name: None,
            };

            // add new ChatMessage to current history
            current_time = Local::now().format("%Y-%m-%d %H:%M:%S").to_string(); // 2024-10-21 16:35:47
            insert_message(&uuid, message, current_time, DataType::Audio(input_audio_data), false);
            event!(Level::INFO, "{} query {} send request ...", uuid, num);
            // prepare parameters
            para_builder.messages(get_messages(&uuid));
            let parameters = para_builder.build().map_err(|e| MyError::ChatCompletionError{error: e})?;
            // channel for send response
            let (sender, mut receiver) = channel(100);
            // send request to api
            let tmp_uuid = uuid.clone();
            let tmp_client = client.clone();
            let stream_task = tokio::spawn(async move {
                match use_stream(&tmp_uuid, sender, tmp_client, parameters).await {
                    Ok(response_info) => {
                        event!(Level::INFO, "{} query {} input token: {}, output token: {}", tmp_uuid, num, response_info.in_token, response_info.out_token);
                        insert_message(&tmp_uuid, response_info.message, response_info.time, DataType::Audio(response_info.base64), false); // add response string message to history
                    },
                    Err(e) => event!(Level::ERROR, "{} query {} receive stream error: {}", tmp_uuid, num, e),
                }
            });

            // wav writer for save assistant audio
            let assistant_id = get_audio_msg_num(&uuid, false)+1;
            let file_path = format!("{}/{}/assistant-{}.wav", PARAS.outpath, &uuid, assistant_id);
            let spec = WavSpec {
                channels: 1,
                sample_rate: max_sample_rate,
                bits_per_sample: 16,
                sample_format: SampleFormat::Int,
            };
            let mut writer = WavWriter::create(&file_path, spec).map_err(|e| MyError::WavError{error: e})?;

            #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
            let spec_clone = WavSpec {
                channels: 1,
                sample_rate: max_sample_rate,
                bits_per_sample: 16,
                sample_format: SampleFormat::Int,
            };
            #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
            let file_path = format!("{}/{}/assistant_voice_clone-{}.wav", PARAS.outpath, &uuid, assistant_id);
            #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
            let mut writer_clone = WavWriter::create(&file_path, spec_clone).map_err(|e| MyError::WavError{error: e})?;

            // receive base64, decode to audio, play
            #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
            audio_data_f32_clone1.clear();
            loop {
                // base64 audio string --> audio bytes --> Vec<i16>
                let mut pcm_data_i16: Vec<i16> = match receiver.recv().await {
                    Some(base64_string) => {
                        let audio_bytes = base64_to_audio(&base64_string)?;
                        audio_bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()
                    },
                    None => Vec::new(),
                };
                // voice clone
                #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
                if PARAS.tone.is_some() {
                    if pcm_data_i16.is_empty() {
                        audio_data_f32_clone2.extend(audio_data_f32_clone1.drain(..).collect::<Vec<f32>>());
                    } else {
                        let audio_data_f32: Vec<f32> = pcm_data_i16.iter().map(|&s| s as f32 / i16::MAX as f32).collect();
                        audio_data_f32_clone1.extend(audio_data_f32);
                    }
                    // send raw voice data to clone
                    if pcm_data_i16.is_empty() || (!audio_data_f32_clone2.is_empty() && audio_data_f32_clone1.len() > clone_length) {
                        println!("send...");
                        if let Err(_) = tx_clone.send((audio_data_f32_clone2.drain(..).collect(), source_audio_file.clone())).await {
                            event!(Level::ERROR, "{} voice clone receiver dropped", uuid);
                        } else {
                            // receive cloned voice
                            if let Some(audio_bytes_cloned) = rx_cloned.recv().await {
                                println!("length={}", audio_bytes_cloned.len());

                                let pcm_data_i16_cloned: Vec<i16> = audio_bytes_cloned.iter().map(|&s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).collect();
                                for &s in &pcm_data_i16_cloned {
                                    writer_clone.write_sample(s).map_err(|e| MyError::WavError{error: e})?;
                                }

                                println!("samples={}", audio_bytes_cloned.len());
                                let source = rodio::buffer::SamplesBuffer::new(1, max_sample_rate, audio_bytes_cloned);
                                sink.append(source);
                            }
                        }
                        audio_data_f32_clone2 = audio_data_f32_clone1.drain(..).collect();
                    } else if audio_data_f32_clone2.is_empty() && audio_data_f32_clone1.len() > clone_length {
                        audio_data_f32_clone2 = audio_data_f32_clone1.drain(..).collect();
                    }
                }
                if pcm_data_i16.is_empty() {
                    break
                } else {
                    if sample_rate > 24000 {
                        // resample 24000 to sample_rate
                        pcm_data_i16 = resample_audio(&pcm_data_i16, 24000, sample_rate)?;
                    }
                    // write to wav file
                    for &s in &pcm_data_i16 {
                        writer.write_sample(s).map_err(|e| MyError::WavError{error: e})?;
                    }
                }
            }

            stream_task.await.map_err(|e| MyError::OtherError{info: format!("Failed to join the stream task: {}", e)})?;
            // The sound plays in a separate thread. This call will block the current thread until the sink has finished playing all its queued sounds.
            sink.sleep_until_end();
            writer.finalize().map_err(|e| MyError::WavError{error: e})?;
            #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
            if PARAS.tone.is_some() {
                writer_clone.finalize().map_err(|e| MyError::WavError{error: e})?;
            }

            // check Q&A number limit
            if num > 100 {
                event!(Level::WARN, "{} have been asked 100 times, continue a new chat", uuid);
                uuid = Uuid::new_v4().to_string();
                num = 1;
            } else {
                num += 1;
            }
            // start receive new input audio
            let _ = tx_start.try_send(true);
        }
    }
    Ok(())
}
