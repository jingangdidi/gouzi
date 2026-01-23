use std::cmp;
use std::collections::HashMap;
use std::fs::{write, create_dir_all, read_to_string};
use std::path::Path;
use std::sync::Mutex;

use chrono::{Local, NaiveDateTime};
use once_cell::sync::Lazy;
use openai_dive::v1::resources::chat::ChatMessage;
use serde::{Serialize, Deserialize};
use tracing::{event, Level};

use voice_clone_lib::error::MyError;

use crate::{
    parse_paras::PARAS,
    //error::MyError,
    utils::merge_user_assistant_wav,
};

/// message data type
#[derive(Serialize, Deserialize, PartialEq)]
pub enum DataType {
    Text(String),  // normal text
    Image(String), // image base64
    Audio(String), // audio base64
}

/// chat data
#[derive(Serialize, Deserialize)]
pub struct ChatData {
    message: ChatMessage, // chat message
    data:    DataType,    // data type
    time:    String,      // time of this message
}

impl ChatData {
    fn new(message: ChatMessage, data: DataType, time: String) -> Self {
        ChatData{message, data, time}
    }
}

/// chat messages history
#[derive(Serialize, Deserialize)]
pub struct History {
    pub uuid:      String,               // chat uuid
    pub messages:  Vec<ChatData>,        // chat history
    pub file:      String,               // save to local file，`uuid/timestamp.log`
    pub prompt:    Option<ChatMessage>,  // prompt
    pub save:      bool,                 // save to file
    pub pop:       usize,                // skip last no answer query
    pub audio_num: [usize; 2],           // current user and assistant audio message number
}

impl History {
    /// new by uuid
    fn new(uuid: &str) -> Self {
        // output path of this uuid
        if let Err(e) = create_uuid_dir(uuid) {
            event!(Level::ERROR, "{}", e);
        }
        // local file
        let tmp_chat_file = format!("{}/{}.log", uuid, Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()); // `uuid/timestamp.log`, `2024-04-04_12-49-50.log`

        History {
            uuid:      uuid.to_string(),
            messages:  vec![],
            file:      tmp_chat_file,
            prompt:    None,
            save:      false,
            pop:       0,
            audio_num: [0; 2],
        }
    }

    /// load from local file by uuid, or init new
    fn load_or_init(uuid: &str) -> Self {
        let tmp_log_file = get_latest_file(format!("{}/{}/", PARAS.outpath, uuid), ".log");
        if tmp_log_file.is_empty() {
            History::new(uuid)
        } else {
            match read_to_string(&tmp_log_file) {
                Ok(s) => {
                    match serde_json::from_str::<Self>(&s) {
                        Ok(s) => s,
                        Err(e) => {
                            event!(Level::ERROR, "{} warning: load previous chat log string to json error: {:?}", uuid, e);
                            History::new(uuid)
                        },
                    }
                },
                Err(e) => {
                    event!(Level::ERROR, "{} warning: read log file {} to string error: {:?}", uuid, tmp_log_file, e);
                    History::new(uuid)
                },
            }
        }
    }

    // remove last `pop` messages
    fn pop_message(&mut self) {
        if self.pop > 0 {
            if self.prompt.is_some() && self.pop == self.messages.len() { // 有prompt，且要去除的数量与总message数相同，则保留第一个message，即prompt
                for _ in 0..self.pop-1 {
                    self.messages.pop();
                }
            } else {
                for _ in 0..self.pop {
                    self.messages.pop();
                }
            }
            // clear pop number
            self.pop = 0;
        }
    }

    /// save current History to json file
    fn save(&mut self) -> Result<(), MyError> {
        // get pop number
        self.pop = self.get_latest_query_num();
        // remove last pop messages
        self.pop_message();
        // set save to false
        self.save = false;
        // History to json
        let chat_log_json_str = serde_json::to_string(&self).map_err(|e| MyError::ToJsonStirngError{uuid: self.uuid.clone(), error: e})?;
        // output file
        let file_with_path = format!("{}/{}", PARAS.outpath, self.file);
        // save to json file
        write(&file_with_path, chat_log_json_str).map_err(|e| MyError::WriteFileError{file: file_with_path, error: e})
    }

    /// get last query number
    fn get_latest_query_num(&self) -> usize {
        let mut num = 0;
        for m in self.messages.iter().rev() {
            if let &ChatMessage::User{..} = &m.message {
                num += 1;
            } else {
                break
            }
        }
        num
    }
}

/// store all chats, key: uuid, value: History
pub static DATA: Lazy<Mutex<HashMap<String, History>>> = Lazy::new(|| Mutex::new(HashMap::new()));

/// insert message to DATA uuid
pub fn insert_message(uuid: &str, message: ChatMessage, time: String, data_type: DataType, is_prompt: bool) {
    let mut data = DATA.lock().unwrap();
    // load uuid json file or init new
    if !data.contains_key(uuid) {
        data.insert(uuid.to_string(), History::load_or_init(uuid));
    }
    let info = data.get_mut(uuid).unwrap();
    // update prompt
    if is_prompt {
        info.prompt = Some(message.clone());
    }
    // check save
    match &message {
        ChatMessage::User{..} => (),
        _ => info.save = true,
    }
    // update current user and assistant audio message number
    match (&data_type, &message) {
        (DataType::Audio(_), ChatMessage::User{..}) => info.audio_num[0] += 1,
        (DataType::Audio(_), ChatMessage::Assistant{..}) => info.audio_num[1] += 1,
        _ => (),
    }
    // insert message
    let chat_data = ChatData::new(message, data_type, time);
    info.messages.push(chat_data);
}

/// load or init
pub fn load_or_init(uuid: &str) {
    let mut data = DATA.lock().unwrap();
    if !data.contains_key(uuid) {
        data.insert(uuid.to_string(), History::load_or_init(uuid));
    }
}

/// get uuid ChatMessage
pub fn get_messages(uuid: &str) -> Vec<ChatMessage> {
    let mut data = DATA.lock().unwrap();
    match data.get_mut(uuid) {
        Some(info) => info.messages.iter().map(|m| m.message.clone()).collect(),
        None => vec![],
    }
}

/// get user message number
pub fn get_audio_msg_num(uuid: &str, is_user: bool) -> usize {
    let data = DATA.lock().unwrap();
    match data.get(uuid) {
        Some(info) => if is_user {
            info.audio_num[0]
        } else {
            info.audio_num[1]
        },
        None => 0,
    }
}

/// save all uuid chat log
pub fn save_all_chat() -> Result<(), MyError> {
    let mut data = DATA.lock().unwrap();
    for (k, v) in data.iter_mut() {
        // save log
        if v.save {
            if let Err(e) = v.save() {
                event!(Level::ERROR, "{} save chat log error: {}", k, e);
            }
        }
        // merge all user and assistant audio into one wav file
        for c in ["", "_voice_clone"] {
            let all_in_one_file = format!("{}/all_in_one{}.wav", k, c);
            let all_in_one = Path::new(&all_in_one_file);
            if v.save || (v.audio_num[0] + v.audio_num[1] > 1 && !(all_in_one.exists() && all_in_one.is_file())) {
                merge_user_assistant_wav(k, cmp::max(v.audio_num[0], v.audio_num[1]))?;
            }
        }
    }
    event!(Level::INFO, "save all chat log done");
    Ok(())
}

/// read local file, `2024-04-04_12-49-50.suffix`
pub fn get_latest_file(p: String, suffix: &str) -> String {
    let tmp_outpath = Path::new(&p);
    if tmp_outpath.exists() && tmp_outpath.is_dir() {
        match tmp_outpath.read_dir() {
            Ok(entrys) => {
                let mut tmp_file = "".to_string(); // newest file
                for entry in entrys {
                    if let Ok(file) = entry {
                        if file.path().is_file() {
                            if let Some(f) = file.path().file_name() {
                                if let Some(s) = f.to_str() {
                                    if s.ends_with(suffix) {
                                        // check file name is timestamp, `2024-04-04_12-49-50.suffix`
                                        if let Ok(_) = NaiveDateTime::parse_from_str(s.strip_suffix(suffix).unwrap(), "%Y-%m-%d_%H-%M-%S") {
                                            tmp_file = format!("{}/{}", p, s);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                tmp_file
            },
            Err(e) => {
                event!(Level::INFO, "warning: read_dir {} error: {:?}", p, e);
                "".to_string()
            },
        }
    } else {
        "".to_string()
    }
}

/// lead local log file, `2024-04-04_12-49-50.log`
pub fn get_latest_log_file(uuid: &str) -> String {
    get_latest_file(format!("{}/{}", PARAS.outpath, uuid), ".log")
}

/// create uuid dir
pub fn create_uuid_dir(uuid: &str) -> Result<(), MyError> {
    let tmp = format!("{}/{}", PARAS.outpath, uuid);
    let tmp_path = Path::new(&tmp);
    if !(tmp_path.exists() && tmp_path.is_dir()) {
        create_dir_all(&tmp).map_err(|e| MyError::CreateDirAllError{dir_name: tmp, error: e})?;
    }
    Ok(())
}
