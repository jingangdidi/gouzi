use chrono::Local;
use futures::StreamExt;
use openai_dive::v1::{
    api::Client,
    endpoints::chat::RoleTrackingStream,
    resources::chat::{
        ChatCompletionParameters,
        ChatMessage,
        ChatMessageContent,
        ChatMessageContentPart,
        DeltaChatMessage,
    },
};
use tokio::sync::mpsc::Sender;
use tracing::{event, Level};

//use crate::error::MyError;
use voice_clone_lib::error::MyError;

/// response result
pub struct ResponseInfo {
    pub time:         String,      // 2025-12-22 14:37:47
    pub text:         String,      // text string
    pub base64:       String,      // base64 string
    pub message:      ChatMessage, // created by text answer
    pub in_token:     u32,         // total input tokens
    pub out_token:    u32,         // answer tokens
    //pub total_tokens: u32,         // input + output tokens
}

/// receive stream response
/// https://github.com/jingangdidi/openai-client/blob/1.4.0-voice/openai_dive/src/v1/resources/chat.rs
/// https://github.com/tjardoo/openai-client/compare/master...jingangdidi:openai-client:1.4.0-voice
/// https://platform.openai.com/docs/guides/audio?example=audio-out
/// https://github.com/openai/openai-python/blob/main/src/openai/types/chat/chat_completion_audio.py
pub async fn use_stream(
    uuid: &str,
    sender: Sender<String>,
    client: Client,
    parameters: ChatCompletionParameters,
) -> Result<ResponseInfo, MyError> {
    let mut whole_text_answer = "".to_string(); // text
    let mut whole_audio_answer = "".to_string(); // audio base64
    let mut in_token = 0;
    let mut out_token = 0;
    //let mut total_tokens = 0;
    let mut role: u8 = 3; // 1: User, 2: System, 3: Assistant, 4: Developer
    let tmp_time = Local::now().format("%Y-%m-%d %H:%M:%S").to_string(); // response time, 2024-10-21 16:35:47
    // create stream
    let stream = client.chat().create_stream(parameters).await.map_err(|e| MyError::ApiError{uuid: uuid.to_string(), error: e})?;
    let mut tracked_stream = RoleTrackingStream::new(stream);
    // receive stream
    'outer: while let Some(response) = tracked_stream.next().await {
        let chat_response = match response {
            Ok(r) => r,
            Err(e) => { // llm server maybe error
                event!(Level::ERROR, "{} {:?}", uuid, e);
                break;
            },
        };
        for choice in chat_response.choices { // 这里要用`for`，不能用`for_each()`，`choice`不是async报错
            match &choice.delta {
                DeltaChatMessage::User{content: ChatMessageContent::Text(c), ..} => {
                    role = 1;
                    whole_text_answer += &c;
                    if let Err(e) = sender.send(c.to_string()).await {
                        event!(Level::WARN, "{} channel send error: {:?}", uuid, e);
                        break 'outer; // user stop receive
                    }
                },
                DeltaChatMessage::System{content: ChatMessageContent::Text(c), ..} => {
                    role = 2;
                    whole_text_answer += &c;
                    if let Err(e) = sender.send(c.to_string()).await {
                        event!(Level::WARN, "{} channel send error: {:?}", uuid, e);
                        break 'outer; // user stop receive
                    }
                },
                DeltaChatMessage::Developer{content: ChatMessageContent::Text(c), ..} => {
                    role = 4;
                    whole_text_answer += &c;
                    if let Err(e) = sender.send(c.to_string()).await {
                        event!(Level::WARN, "{} channel send error: {:?}", uuid, e);
                        break 'outer; // user stop receive
                    }
                },
                DeltaChatMessage::Assistant{content: tmp_content, reasoning_content: tmp_reasoning_content, audio: tmp_audio, ..} => {
                    role = 3;
                    // get audio base64
                    if let Some(a) = tmp_audio {
                        // send audio
                        whole_audio_answer += &a.data;
                        if let Err(e) = sender.send(a.data.to_string()).await {
                            event!(Level::WARN, "{} channel send error: {:?}", uuid, e);
                            break 'outer; // user stop receive
                        }
                    }
                    // text response
                    match (tmp_content, tmp_reasoning_content) {
                        (Some(ChatMessageContent::Text(c)), None) => whole_text_answer += &c, // text answer
                        (Some(ChatMessageContent::ContentPart(c_part)), None) => {
                            for c in c_part {
                                match c {
                                    ChatMessageContentPart::Text(text_part) => whole_text_answer += &text_part.text,
                                    ChatMessageContentPart::Image(image_part) => whole_text_answer += &image_part.image_url.url,
                                    ChatMessageContentPart::Audio(audio_part) => {
                                        whole_text_answer += &audio_part.input_audio.data;
                                    },
                                }
                            }
                        },
                        (None, Some(c)) => whole_text_answer += &c, // reasoning
                        _ => continue,
                    }
                },
                DeltaChatMessage::Untagged{content: tmp_content, reasoning_content: tmp_reasoning_content, audio: tmp_audio, ..} => {
                    role = 3;
                    // get audio base64
                    if let Some(a) = tmp_audio {
                        // send audio
                        whole_audio_answer += &a.data;
                        if let Err(e) = sender.send(a.data.to_string()).await {
                            event!(Level::WARN, "{} channel send error: {:?}", uuid, e);
                            break 'outer; // user stop receive
                        }
                    }
                    // text response
                    match (tmp_content, tmp_reasoning_content) {
                        (Some(ChatMessageContent::Text(c)), None) => whole_text_answer += &c, // text answer
                        (Some(ChatMessageContent::ContentPart(c_part)), None) => {
                            for c in c_part {
                                match c {
                                    ChatMessageContentPart::Text(text_part) => whole_text_answer += &text_part.text,
                                    ChatMessageContentPart::Image(image_part) => whole_text_answer += &image_part.image_url.url,
                                    ChatMessageContentPart::Audio(audio_part) => {
                                        whole_text_answer += &audio_part.input_audio.data;
                                    },
                                }
                            }
                        },
                        (None, Some(c)) => whole_text_answer += &c, // reasoning
                        _ => continue,
                    }
                },
                _ => (),
            }
        }
        // get token usage from last response
        if let Some(usage) = chat_response.usage {
            // total input tokens, contains history
            if let Some(prompt_tokens) = usage.prompt_tokens {
                in_token = prompt_tokens;
            }
            // answer tokens
            if let Some(completion_tokens) = usage.completion_tokens {
                out_token = completion_tokens;
            }
            /*
            // total token
            total_tokens = usage.total_tokens;
            */
        }
    }
    // if whole_text_answer is empty, send `no response result` to client
    if whole_text_answer.is_empty() {
        whole_text_answer += "no response result";
        if let Err(e) = sender.send("no response result".to_string()).await {
            event!(Level::WARN, "{} channel send error: {:?}", uuid, e);
        } else {
            event!(Level::WARN, "{} no response result", uuid);
        }
    }
    // response text massage
    let message = match role {
        1 => ChatMessage::User{
            content: ChatMessageContent::Text(whole_text_answer.clone()),
            name: None,
        },
        2 => ChatMessage::System{
            content: ChatMessageContent::Text(whole_text_answer.clone()),
            name: None,
        },
        3 => ChatMessage::Assistant{
            content: Some(ChatMessageContent::Text(whole_text_answer.clone())),
            reasoning_content: None,
            refusal: None,
            name: None,
            audio: None,
            tool_calls: None,
        },
        4 => ChatMessage::Developer{
            content: ChatMessageContent::Text(whole_text_answer.clone()),
            name: None,
        },
        _ => ChatMessage::User{
            content: ChatMessageContent::Text(whole_text_answer.clone()),
            name: None,
        },
    };
    Ok(ResponseInfo {
        time:   tmp_time,           // 2025-12-22 14:37:47
        text:   whole_text_answer,  // text string
        base64: whole_audio_answer, // base64 string
        message,      // created by text answer
        in_token,     // total input tokens
        out_token,    // answer tokens
        //total_tokens, // input + output tokens
    })
}
