use std::io;
use std::num::ParseIntError;
use std::string::FromUtf8Error;

#[cfg(any(feature = "cpu", feature = "cuda", feature = "metal"))]
use candle_core::error::Error as candle_error;
use cpal::{
    DeviceNameError,
    DefaultStreamConfigError,
    BuildStreamError,
    PlayStreamError,
    SupportedStreamConfigsError,
};
use base64::DecodeError;
use hound::Error as hound_error;
use openai_dive::v1::{
    resources::chat::ChatCompletionParametersBuilderError,
    error::APIError,
};
use rodio::{
    stream::StreamError,
    decoder::DecoderError,
};
use rubato::{
    ResamplerConstructionError,
    ResampleError,
};
use safetensors::tensor::SafeTensorError as safe_tensor_error;
use serde_json::Error as json_error;
use symphonia::core::errors::Error as symphonia_error;
use thiserror::Error;

/// my error
/// https://github.com/dtolnay/thiserror
/// https://crates.io/crates/thiserror
/// https://juejin.cn/post/7272005801081126968
/// https://www.shakacode.com/blog/thiserror-anyhow-or-how-i-handle-errors-in-rust-apps/
/// https://rustcc.cn/article?id=1e20f814-c7d5-4aca-bb67-45dcfb65d9f9
#[derive(Debug, Error)]
pub enum MyError {
    // read file error
    #[error("Error - fs::read {file}: {error}")]
    ReadFileError{file: String, error: io::Error},

    // open file error
    #[error("Error - fs::File::open {file}: {error}")]
    OpenFileError{file: String, error: io::Error},

    // create file error
    #[error("Error - fs::create {file}: {error}")]
    CreateFileError{file: String, error: io::Error},

    // create dir error
    #[error("Error - fs::create_dir_all {dir_name}: {error}")]
    CreateDirAllError{dir_name: String, error: io::Error},

    // write string to file error
    #[error("Error - fs::write {file}: {error}")]
    WriteFileError{file: String, error: io::Error},

    // read file lines error
    #[error("Error - read lines {file}: {error}")]
    LinesError{file: String, error: io::Error},

    // read dir error
    #[error("Error - read_dir {dir}: {error}")]
    ReadDirError{dir: String, error: io::Error},

    // delete dir error
    #[error("Error - fs::remove_dir {dir}: {error}")]
    RemoveDirError{dir: String, error: io::Error},

    // delete file error
    #[error("Error - fs::remove_file {file}: {error}")]
    RemoveFileError{file: String, error: io::Error},

    // read file content to string error
    #[error("Error - read_to_string {file}: {error}")]
    ReadToStringError{file: String, error: io::Error},

    // convert string to other type error
    #[error("Error - parse {from} -> {to}: {error}")]
    ParseStringError{from: String, to: String, error: ParseIntError},

    // dir not exist error
    #[error("Error - {dir} does not exist")]
    DirNotExistError{dir: String},

    // file not exist error
    #[error("Error - {file} does not exist")]
    FileNotExistError{file: String},

    // read file content as UTF-8 error
    #[error("Error - {file} to UTF-8: {error}")]
    FileContentToUtf8Error{file: String, error: FromUtf8Error},

    // init chat builder error
    #[error("Error - ChatCompletionParametersBuilder: {error}")]
    ChatCompletionError{error: ChatCompletionParametersBuilderError},

    // api error
    #[error("Error - {uuid} OpenAI APIError: {error}")]
    ApiError{uuid: String, error: APIError},

    // 字符串转json错误
    #[error("Error - string to json: {error}")]
    StringToJsonError{error: json_error},

    // convert to json string error
    #[error("Error - to json string: {error}")]
    ToJsonStirngError{uuid: String, error: json_error},

    // json to string error
    #[error("Error - serde_json::to_string: {error}")]
    JsonToStringError{error: io::Error},

    // parse json string error
    #[error("Error - serde_json::from_str: {error}")]
    SerdeJsonFromStrError{error: json_error},

    // struct json Value error
    #[error("Error - struct to json Value: {error}")]
    StructToJsonValueError{error: json_error},

    // parse json Value to struct error
    #[error("Error - serde_json::from_value: {error}")]
    SerdeJsonToStructError{error: json_error},

    // response content to json error
    #[error("Error - response text to json: {error}")]
    ResponseTextToJsonError{error: json_error},

    // base64 to audio error
    #[error("Error - decode base64 to audio: {error}")]
    Base64DecodeError{error: DecodeError},

    // interfacing with audio output error
    #[error("Error - interfacing with audio output: {error}")]
    AudioStreamError{error: StreamError},

    // creating a audio decoder error
    #[error("Error - creating audio decoder: {error}")]
    AudioDecoderError{error: DecoderError},

    // retrieve supported stream config error
    #[error("Error - retrieve supported stream config: {error}")]
    RetrieveSupportedStreamConfigError{error: SupportedStreamConfigsError},

    // retrieve a device name error
    #[error("Error - retrieve device name: {error}")]
    RetrieveDeviceNameError{error: DeviceNameError},

    // get default input stream config error
    #[error("Error - get default input stream config: {error}")]
    GetDefaultStreamConfigError{error: DefaultStreamConfigError},

    // build input stream error
    #[error("Error - build input stream: {error}")]
    BuildInputStreamError{error: BuildStreamError},

    // paly input stream error
    #[error("Error - play input stream: {error}")]
    PlayInputStreamError{error: PlayStreamError},

    // create new resampler error
    #[error("Error - create new resampler: {error}")]
    CreateResamplerError{error: ResamplerConstructionError},

    // create new resampler error
    #[error("Error - run resampler: {error}")]
    RunResamplerError{error: ResampleError},

    // wav error
    #[error("Error - wav: {error}")]
    WavError{error: hound_error},

    // other error
    #[error("Error - {info}")]
    OtherError{info: String},

    // candle错误
    #[cfg(any(feature = "cpu", feature = "cuda", feature = "metal"))]
    #[error("Error - candle: {0}")]
    CandleError(#[from] candle_error),

    // 解码音频文件错误
    #[error("Error - load audio: {0}")]
    LoadAudioError(#[from] symphonia_error),

    // hound错误
    #[error("Error - hound: {0}")]
    HoundError(#[from] hound_error),

    // SafeTensor错误
    #[error("Error - SafeTensor error: {0}")]
    SafeTensorError(#[from] safe_tensor_error),

    // para error
    #[error("Error - {para}")]
    ParaError{para: String},

    // 其他错误
    #[error("Error - {info}")]
    NormalError{info: String},

    // 常规io::Error，这里可以改为向上面那样将错误传过来，但不知道还能否使用`#[from]`
    #[error("I/O error occurred")]
    IoError(#[from] io::Error),
}
