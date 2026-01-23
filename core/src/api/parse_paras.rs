use std::collections::HashMap;
use std::env::current_exe;
use std::fs::{write, read_to_string, create_dir_all, remove_dir_all}; // remove_dir只删除空文件夹
use std::path::{Path, PathBuf};
use std::process::exit;

use argh::FromArgs;
use chrono::NaiveDateTime;
use once_cell::sync::Lazy;
use ron::de::from_str;
use serde::Deserialize;

use voice_clone_lib::error::MyError;

use crate::voice::Voice;

/// global paras
pub static PARAS: Lazy<ParsedParas> = Lazy::new(|| {
    match parse_para() {
        Ok(p) => p,
        Err(e) => {
            println!("{}", e);
            exit(1);
        },
    }
});

#[derive(FromArgs)]
#[argh(help_triggers("-h", "--help"))] // https://github.com/google/argh/pull/106
/// server for audio assistant
struct Paras {
    /// config file, contain api_key, endpoint, model name
    #[argh(option, short = 'c')]
    config: Option<String>,

    /// previous uuid
    #[argh(option, short = 'u')]
    uuid: Option<String>,

    /// prompt index
    #[argh(option, short = 'p')]
    prompt: Option<usize>,

    /// voice clone tone color file
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    #[argh(option, short = 'T')]
    tone: Option<String>,

    /// openvoice model path, default: ./checkpoints_v2/converter
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    #[argh(option, short = 'M')]
    model: Option<String>,

    /// voice, support: 1-49
    #[argh(option, short = 'v')]
    voice: Option<usize>,

    /// show all voices
    #[argh(switch, short = 'V')]
    voice_show: bool,

    /// the duration (in milliseconds) of silence after which speech is considered to have ended. Default: 2000ms
    #[argh(option, short = 's')]
    silence_threshold: Option<usize>,

    /// the minimum duration (in milliseconds) of a speech segment to be considered valid. Speech shorter than this threshold will be ignored. Default: 100ms
    #[argh(option, short = 't')]
    min_speech_time: Option<usize>,

    /// play user input audio
    #[argh(switch, short = 'P')]
    play_user_audio: bool,

    /// output path, default: ./chat-log
    #[argh(option, short = 'o')]
    outpath: Option<String>,
}

/// paras
///#[derive(Debug)]
pub struct ParsedParas {
    pub uuid:              Option<String>,             // continue previous chat
    pub prompt:            Option<String>,             // what prompt to use, default no prompt
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    pub tone:              Option<PathBuf>,            // voice clone tone color file
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    pub model:             Option<(PathBuf, PathBuf)>, // openvoice model path, default: ./checkpoints_v2/converter
    pub voice:             String,                     // what voice to use, default 1 (Cherry)
    pub silence_threshold: usize,                      // the duration (in milliseconds) of silence after which speech is considered to have ended. Default is 2000ms
    pub min_speech_time:   usize,                      // the minimum duration (in milliseconds) of a speech segment to be considered valid. Speech shorter than this threshold will be ignored. Default: 100ms
    pub play_user_audio:   bool,                       // play user input audio
    pub outpath:           String,                     // output path，不存在则创建，已存在则删除其中的空uuid文件夹，默认./chat-log，不需要加上`/`或`\`后缀（加上了会自动去除），保存chat记录、生成的图片、音频等
    pub voices:            Vec<Voice>,                 // all voice
    pub config_para:       ConfigPara,                 // config para
}

/// 解析参数
pub fn parse_para() -> Result<ParsedParas, MyError> {
    let para: Paras = argh::from_env();
    let voices = Voice::init_all_voices();
    if para.voice_show {
        for (i, v) in voices.iter().enumerate() {
            println!("{}\t{}\t{}\t{}", i, v.voice, v.name, v.description);
        }
        exit(1);
    }
    let config_para = ConfigPara::new(para.config, &voices)?;
    #[allow(unused_mut)]
    let mut out: ParsedParas = ParsedParas{
        uuid: para.uuid,
        prompt: match para.prompt {
            Some(p) => {
                if p == 0 || p > config_para.prompts.len() {
                    return Err(MyError::ParaError{para: format!("-p must > 0 and <= {}, not {}", config_para.prompts.len(), p)})
                }
                Some(config_para.prompts[p-1].content.clone())
            },
            None => None,
        },
        #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
        tone: match para.tone { // voice clone tone color file
            Some(t) => {
                let tmp_path = PathBuf::from(&t);
                if !(tmp_path.exists() && tmp_path.is_file()) {
                    return Err(MyError::FileNotExistError{file: t})
                }
                Some(tmp_path)
            },
            None => None,
        },
        #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
        model: None,
        voice: match para.voice { // what voice to use, default 1 (Cherry)
            Some(v) => {
                if v == 0 || v > voices.len() {
                    return Err(MyError::ParaError{para: format!("-v must > 0 and <= {}, not {}", voices.len(), v)})
                }
                voices[v-1].voice.clone()
            },
            None => voices[0].voice.clone(),
        },
        silence_threshold: match para.silence_threshold { // the duration (in milliseconds) of silence after which speech is considered to have ended. Default is 2000ms
            Some(s) => s,
            None => config_para.silence_threshold,
        },
        min_speech_time: match para.min_speech_time { // the minimum duration (in milliseconds) of a speech segment to be considered valid. Speech shorter than this threshold will be ignored. Default: 100ms
            Some(t) => t,
            None => config_para.min_speech_time,
        },
        play_user_audio: if para.play_user_audio || config_para.play_user_audio { // play user input audio
            true
        } else {
            false
        },
        outpath: match para.outpath { // output path，不存在则创建，已存在则删除其中的空uuid文件夹，默认./chat-log，不需要加上`/`或`\`后缀（加上了会自动去除），保存chat记录、生成的图片、音频等
            Some(o) => get_outpath(&o),
            None => {
                if config_para.outpath.is_empty() {
                    "./chat-log".to_string()
                } else {
                    get_outpath(&config_para.outpath)
                }
            },
        },
        voices,
        config_para,
    };
    // 输出路径不存在则创建，已存在则删除其中的空uuid文件夹
    let tmp_outpath = Path::new(&out.outpath);
    if !(tmp_outpath.exists() && tmp_outpath.is_dir()) { // 指定输出路径不存在则创建
        if let Err(err) = create_dir_all(&tmp_outpath) {
            return Err(MyError::CreateDirAllError{dir_name: out.outpath, error: err})
        }
    } else { // 遍历指定输出路径下每个文件夹，如果是空，或仅含有`prompt.txt`一个文件，则删除
        remove_no_log_folder(tmp_outpath, &out.outpath);
    }
    // get model config and ckpt
    #[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
    if out.tone.is_some() {
        out.model = Some(check_openvoice_model(para.model)?);
    }
    Ok(out)
}

/// check openvoice model file, return config.json and checkpoint.pth
#[cfg(any(feature = "voice_clone_cpu", feature = "voice_clone_cuda", feature = "voice_clone_metal"))]
fn check_openvoice_model(path: Option<String>) -> Result<(PathBuf, PathBuf), MyError> {
    // check model path
    let tmp_path = {
        let (tmp_path, p_str) = match path {
            Some(p) => (PathBuf::from(&p), p),
            None => {
                let tmp_path = "./checkpoints_v2/converter/".to_string();
                (PathBuf::from(&tmp_path), tmp_path)
            },
        };
        if !(tmp_path.exists() && tmp_path.is_dir()) {
            return Err(MyError::DirNotExistError{dir: p_str})
        }
        tmp_path
    };
    // check config.json
    let mut tmp_config = tmp_path.clone();
    tmp_config.push("config.json");
    if !(tmp_config.exists() && tmp_config.is_file()) {
        return Err(MyError::FileNotExistError{file: tmp_config.to_str().unwrap().to_string()})
    }
    // check checkpoint.pth
    let mut tmp_checkpoint = tmp_path.clone();
    tmp_checkpoint.push("checkpoint.pth");
    if !(tmp_checkpoint.exists() && tmp_checkpoint.is_file()) {
        return Err(MyError::FileNotExistError{file: tmp_checkpoint.to_str().unwrap().to_string()})
    }
    Ok((tmp_config, tmp_checkpoint))
}

/// 去除输出路径的后缀“/”或“\”
fn get_outpath(o: &str) -> String {
    if o.ends_with("/") {
        o.strip_suffix("/").unwrap().to_string()
    } else if o.ends_with("\\") {
        o.strip_suffix("\\").unwrap().to_string()
    } else {
        o.to_string()
    }
}

/// 删除输出路径下不含有chat记录的uuid文件夹
fn remove_no_log_folder(p: &Path, outpath: &str) {
    let mut rm_it: bool;
    match p.read_dir() { // 读取指定输出路径
        Ok(uuid_dirs) => {
            for i in uuid_dirs { // 遍历指定输出路径下每项
                if let Ok(entry) = i {
                    let uuid_path = entry.path();
                    if uuid_path.is_dir() { // 判断是否是文件夹
                        if let Ok(j) = uuid_path.read_dir() { // 读取该文件夹
                            rm_it = true;
                            for file in j {
                                if let Ok(ff) = file {
                                    if let Some(ff_str) = ff.path().file_name().unwrap().to_str() {
                                        if file_name_timestamp_txt_html(ff_str) { // 是否是chat记录文件，例如：`2025-01-19_15-21-56.html`或`2025-01-19_15-21-56.log`
                                            rm_it = false;
                                            break
                                        }
                                    }
                                }
                            }
                            if rm_it { // 删除该uuid文件夹
                                if let Err(e) = remove_dir_all(&uuid_path) {
                                    println!("{}", MyError::RemoveDirError{dir: uuid_path.to_str().unwrap().to_string(), error: e}); // 这里不要用`{:?}`，会打印结构体而不是打印指定的错误信息
                                }
                            }
                        }
                    }
                }
            }
        },
        Err(e) => {
            println!("{}", MyError::ReadDirError{dir: outpath.to_string(), error: e}); // 这里不要用`{:?}`，会打印结构体而不是打印指定的错误信息
        },
    }
}

/// 检查文件名是否是`年-月-日_时-分-秒`时间戳，且是txt或html格式
/// 例如：`2025-01-19_15-21-56.html`或`2025-01-19_15-21-56.log`
fn file_name_timestamp_txt_html(name: &str) -> bool {
    let time_str: Vec<&str> = name.split('.').collect(); // 获取文件名以“.”分隔的切片
    if time_str.len() == 2 {
        match NaiveDateTime::parse_from_str(&time_str[0], "%Y-%m-%d_%H-%M-%S") {
            Ok(_) => true,
            Err(_) => false,
        }
    } else {
        false
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Model {
    pub name:        String, // 模型名称，例如："deepseek"
    pub discription: String, // 模型描述信息，例如："全面升级为 DeepSeek-V3"
    pub group:       String, // 模型分组，例如："DeepSeek"，将相同组的模型相邻放置，下拉时会按照组分开
    pub is_default:  bool,   // 是否将该模型作为默认模型
    pub is_cot:      bool,   // 是否是思维链模型
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModelGroup {
    pub provider: String,     // 模型提供者，例如："deepseek"、"cluade"、"openai"、"gemini"、"myself"
    pub api_key:  String,     // api-key，例如："sk-xxx"
    pub endpoint: String,     // html地址，例如："https://api.deepseek.com/v1"
    pub models:   Vec<Model>, // 所有模型
}

#[derive(Debug, Deserialize)]
pub struct Prompt {
    #[allow(unused)]
    pub name:    String,
    pub content: String,
}

#[derive(Deserialize)]
struct Para {
    voice:             String,          // audio voice
    silence_threshold: usize,           // the duration (in milliseconds) of silence after which speech is considered to have ended. Default: 2000ms
    min_speech_time:   usize,           // the minimum duration (in milliseconds) of a speech segment to be considered valid. Speech shorter than this threshold will be ignored. Default: 100ms
    play_user_audio:   bool,            // play user input audio
    outpath:           String,          // output path
    model_config:      Vec<ModelGroup>, // models
    prompts:           Vec<Prompt>,     // prompts
}

/// store para from config.txt
///#[derive(Debug)]
pub struct ConfigPara {
    pub voice:             String,                           // audio voice
    pub silence_threshold: usize,                            // the duration (in milliseconds) of silence after which speech is considered to have ended. Default: 2000ms
    pub min_speech_time:   usize,                            // the minimum duration (in milliseconds) of a speech segment to be considered valid. Speech shorter than this threshold will be ignored. Default: 100ms
    pub play_user_audio:   bool,                             // play user input audio
    pub outpath:           String,                           // output path
    pub prompts:           Vec<Prompt>,                      // all prompts
    pub group_model:       HashMap<String, ModelGroup>,      // key: provider, value: models in this group
    pub model_group:       HashMap<String, (String, usize)>, // key: model name, value: (model provider, index)
    pub default_model:     String,                           // default model
}

impl ConfigPara {
    fn new(config_file: Option<String>, voices: &Vec<Voice>) -> Result<Self, MyError> {
        // 获取参数文件，先在当前路径下检查是否有config.txt，如果没有，再去程序所在路径下检查是否有config.txt，还没有则在当前路径下生成一个模板config.txt，供用户修改
        let config_file = match config_file {
            Some(c) => PathBuf::from(c),
            None => { // 没有指定参数文件
                let tmp_config = Path::new("config.txt");
                if !(tmp_config.exists() && tmp_config.is_file()) { // 当前路径下没有config.txt
                    let cfg = match current_exe() { // 检查程序所在路径下是否有config.txt
                        Ok(exe_path) => {
                            let cfg_path = exe_path.with_file_name("config.txt"); // 将路径的程序名替换为config.txt
                            if cfg_path.exists() && cfg_path.is_file() {
                                Some(cfg_path)
                            } else {
                                None
                            }
                        }
                        Err(_) => None,
                    };
                    match cfg {
                        Some(c) => c,
                        None => { // 在当前路径下生成一个示例模板，用户基于此进行修改
                            if let Err(e) = write("config.txt", include_str!("../../../config_template.txt")) {
                                return Err(MyError::WriteFileError{file: "./config.txt".to_string(), error: e})
                            }
                            return Err(MyError::ParaError{para: "The config.txt is missing, please revise the generated config.txt".to_string()})
                        },
                    }
                } else { // 当前路径下有config.txt，则使用该参数文件
                    PathBuf::from("config.txt")
                }
            },
        };
        let all_para: Para = match from_str(&read_to_string(config_file)?) {
            Ok(p) => p,
            Err(e) => return Err(MyError::ParaError{para: format!("parse config file error, {:?}", e)}),
        };
        // voice
        let voice = if all_para.voice.is_empty() {
            voices[0].voice.clone()
        } else {
            match voices.iter().find(|v| v.voice == all_para.voice) {
                Some(v) => v.voice.clone(),
                None => return Err(MyError::ParaError{para: format!("not support this voice \"{}\" in config file", all_para.voice)}),
            }
        };
        // models
        let mut group_model: HashMap<String, ModelGroup> = HashMap::new();
        let mut model_group: HashMap<String, (String, usize)> = HashMap::new();
        let mut default_model = "".to_string(); // default model
        for c in all_para.model_config {
            if group_model.contains_key(&c.provider) {
                return Err(MyError::ParaError{para: format!("The config file must not contain duplicate providers: {}", c.provider)})
            }
            group_model.insert(c.provider.clone(), c.clone());
            for (i, m) in c.models.iter().enumerate() {
                model_group.insert(m.name.clone(), (c.provider.clone(), i));
                if m.is_default {
                    if default_model.is_empty() {
                        default_model = m.name.clone();
                    } else {
                        return Err(MyError::ParaError{para: format!("The default model permits only one, however, both {} and {} were detected.", default_model, m.name)})
                    }
                }
            }
        }
        Ok(Self {
            voice,
            silence_threshold: all_para.silence_threshold,
            min_speech_time: all_para.min_speech_time,
            play_user_audio: all_para.play_user_audio,
            outpath: all_para.outpath,
            prompts: all_para.prompts,
            group_model,
            model_group,
            default_model,
        })
    }

    /// get model by model name, return: (api_key, endpoint, cot)
    pub fn get_model_by_name(&self, name: &str) -> Result<(String, String, bool), MyError> {
        match self.model_group.get(name) {
            Some((group, index)) => {
                match self.group_model.get(group) {
                    Some(m) => Ok((m.api_key.clone(), m.endpoint.clone(), m.models[*index].is_cot)),
                    None => Err(MyError::ParaError{para: format!("no such model group: {}", group)}),
                }
            },
            None => Err(MyError::ParaError{para: format!("no such model: {}", name)}),
        }
    }

    /// get default model, return: (api_key, endpoint, cot)
    pub fn get_default_model(&self) -> Result<(String, String, bool), MyError> {
        self.get_model_by_name(&self.default_model)
    }
}
