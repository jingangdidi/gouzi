use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};

use candle_core::{
    Device,
    DType,
    Tensor,
    utils::{
        cuda_is_available,
        metal_is_available,
    },
};
use candle_nn::VarBuilder;
use memmap2::MmapOptions;
use safetensors::SafeTensors;
use tokio::sync::mpsc::{
    Sender,
    Receiver,
};

use crate::{
    audio::{
        load_audio::load_audio,
        resample::resample,
    },
    model::tone_color_converter::ToneColorConverter,
    error::MyError,
};

use crate::simple_vad::voice_activity_detector::split_audio_data_vad;

/// 1. load voice clone model
/// 2. receive Vec<f32> audio data
/// 3. voice clone
/// 3. send out cloned Vec<f32> voice data
pub async fn convert_voice(mut rx_audio: Receiver<(Vec<f32>, PathBuf)>, tx_audio: Sender<Vec<f32>>, sample_rate: u32, target_audio_file: &Path, config: &Path, ckpt: &Path) -> Result<(), MyError> {
    // 加载参数文件
    let device = if (cfg!(target_os = "windows") || cfg!(target_os = "linux")) && cfg!(feature = "cuda") && cuda_is_available() {
        Device::new_cuda(0)?
    } else if cfg!(target_os = "macos") && metal_is_available() {
        Device::new_metal(0)?
    } else {
        Device::Cpu
    };

    let vb = VarBuilder::from_pth(ckpt, DType::F32, &device)?;

    // init model
    let tone_color_converter = ToneColorConverter::new(config, vb.clone())?;

    // store all audio file tone color
    let mut tone_colors: HashMap<PathBuf, Tensor> = HashMap::new(); // key: audio file path, value: tone color Tenser
    tone_colors.insert(PathBuf::from("./source_voice/Cherry.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Cherry.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Serena.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Serena.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Ethan.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Ethan.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Chelsie.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Chelsie.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Momo.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Momo.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Vivian.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Vivian.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Moon.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Moon.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Maia.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Maia.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Kai.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Kai.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Nofish.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Nofish.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Bella.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Bella.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Jennifer.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Jennifer.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Ryan.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Ryan.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Katerina.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Katerina.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Aiden.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Aiden.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Eldric+Sage.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Eldric+Sage.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Mia.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Mia.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Mochi.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Mochi.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Bellona.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Bellona.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Vincent.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Vincent.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Bunny.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Bunny.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Neil.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Neil.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Elias.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Elias.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Arthur.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Arthur.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Nini.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Nini.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Ebona.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Ebona.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Seren.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Seren.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Pip.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Pip.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Stella.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Stella.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Bodega.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Bodega.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Sonrisa.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Sonrisa.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Alek.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Alek.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Dolce.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Dolce.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Sohee.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Sohee.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Ono+Anna.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Ono+Anna.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Lenn.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Lenn.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Emilien.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Emilien.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Andre.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Andre.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Radio+Gol.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Radio+Gol.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Jada.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Jada.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Dylan.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Dylan.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Li.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Li.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Marcus.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Marcus.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Roy.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Roy.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Peter.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Peter.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Sunny.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Sunny.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Eric.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Eric.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Rocky.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Rocky.tone"), &device)?);
    tone_colors.insert(PathBuf::from("./source_voice/Kiki.wav"), load_tone_color_from_bytes(include_bytes!("../../source_voice/Kiki.tone"), &device)?);

    while let Some((raw_audio_data, source_audio_file)) = rx_audio.recv().await {
        println!("got...");
        // prepare source tone color
        if !tone_colors.contains_key(&source_audio_file) {
            let source_se = get_se_from_file(&tone_color_converter, &source_audio_file, &device)?;
            // insert new tone color to HashMap
            tone_colors.insert(source_audio_file.clone(), source_se);
        }
        // prepare target tone color
        if !tone_colors.contains_key(target_audio_file) {
            let target_se = get_se_from_file(&tone_color_converter, target_audio_file, &device)?;
            // insert new tone color to HashMap
            tone_colors.insert(target_audio_file.to_path_buf(), target_se);
        }
        // get source ad target tone color
        let source_se = tone_colors.get(&source_audio_file).unwrap();
        let target_se = tone_colors.get(target_audio_file).unwrap();
        // voice clone
        let new_audio_data = tone_color_converter.convert(
            raw_audio_data, // raw audio data
            sample_rate,
            source_se, // src_se
            target_se, // tgt_se
            0.3, // tau
        )?;
        // send result audio
        let _ = tx_audio.try_send(new_audio_data);
        println!("send out...");
    }
    Ok(())
}

/// extract tone color
fn get_se_from_file(tone_color_converter: &ToneColorConverter, audio_file: &Path, device: &Device) -> Result<Tensor, MyError> {
    let se_file = audio_file.with_extension("tone");
    let se_data = if se_file.exists() && se_file.is_file() { // load tone color from file
        load_tone_color_from_file(&se_file, device)?
    } else { // extract tone color from audio file
        let audio_data = extract_audio_data(audio_file)?;
        tone_color_converter.extract_se(audio_data)?
    };
    //println!("\n\nsource_se:\n{:?}", source_se.squeeze(0)?.squeeze(1)?.to_vec1::<f32>());
    // save tone clolr
    se_data.save_safetensors("tone", &se_file)?;
    Ok(se_data)
}

/// 1. load audio file, resample
/// 2. split audio by vad, get start and end position
/// 3. split raw f32 audio data
pub fn extract_audio_data(file: &Path) -> Result<Vec<Vec<f32>>, MyError> {
    // do not need ffmpeg!
    let audio_data_f32 = load_audio(file, Some(16000))?.samples; // 24000/44100 --> 16000

    let for_norm = f32::max(audio_data_f32.iter().map(|x| x.abs()).max_by(|a, b| a.partial_cmp(b).unwrap()).unwrap(), 0.1);
    let audio_data_f32_norm: Vec<f32> = audio_data_f32.iter().map(|x| x / for_norm).collect();

    // 2. get start and end activity by vad
    let segments: Vec<(usize, usize)> = split_audio_data_vad(audio_data_f32_norm, 16000, false)?;

    // 3. split raw f32 audio data
    let audio_data = load_audio(file, None)?;
    let audio_data_f32 = audio_data.samples;
    let sample_rate: u32 = audio_data.sample_rate;

    let ratio = sample_rate as f32 / 16000.0;
    let mut final_audio_data: Vec<Vec<f32>> = vec![];
    let mut final_audio_data_merged: Vec<f32> = vec![];
    for i in segments {
        //println!("start: {}, end: {}", i.0, i.1);
        let tmp_data = audio_data_f32[(i.0 as f32 * ratio).round() as usize..(i.1 as f32 * ratio).round() as usize].to_vec();
        final_audio_data_merged.extend_from_slice(&tmp_data);
        final_audio_data.push(tmp_data);
    }
    let total_length = final_audio_data_merged.len();
    let num_splits = if total_length > (sample_rate as usize * 10) {
        (total_length as f32 / 10.0 / sample_rate as f32).round() as usize
    } else {
        1
    }; // split by 10 seconds
    let interval = total_length / num_splits; // length of each chunk

    let mut final_audio_data: Vec<Vec<f32>> = vec![];
    let mut start = 0;
    let mut end: usize;
    for i in 0..num_splits {
        end = total_length.min(start + interval);
        if i == num_splits - 1 {
            end = total_length;
        }
        let y = &final_audio_data_merged[start..end];
        let n_samples = (y.len() as f32 * 22050.0 / sample_rate as f32).ceil() as usize;
        let mut after_resample = resample(y, sample_rate, 22050, true);
        if after_resample.len() > n_samples { // get first n_samples
            after_resample.truncate(n_samples);
        } else { // padding 0
            after_resample.extend(vec![0.0; n_samples-after_resample.len()]);
        }
        final_audio_data.push(after_resample);
        start = end;
    }

    Ok(final_audio_data)
}

/// load tone color Tensor from `*.tone` safetensors file
fn load_tone_color_from_file(file: &Path, device: &Device) -> Result<Tensor, MyError> {
    let tone_file = File::open(file).map_err(|e| MyError::OpenFileError{file: file.to_str().unwrap().to_string(), error: e})?;
    let buffer = unsafe { MmapOptions::new().map(&tone_file)? };
    let safe_tensors = SafeTensors::deserialize(&buffer)?;
    let tensor_view = safe_tensors.tensor("tone")?;
    Ok(Tensor::from_raw_buffer(tensor_view.data(), DType::F32, tensor_view.shape(), device)?)
}

/// load tone color Tensor from `*.tone` safetensors file
fn load_tone_color_from_bytes(buffer: &[u8], device: &Device) -> Result<Tensor, MyError> {
    let safe_tensors = SafeTensors::deserialize(buffer)?;
    let tensor_view = safe_tensors.tensor("tone")?;
    Ok(Tensor::from_raw_buffer(tensor_view.data(), DType::F32, tensor_view.shape(), device)?)
}
