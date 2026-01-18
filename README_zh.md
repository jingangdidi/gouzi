# chatsong
[![License](https://img.shields.io/badge/license-Apache%202.0-blue?style=flat-square)](https://github.com/jingangdidi/gouzi/blob/main/LICENSE)

[English readme](https://github.com/jingangdidi/gouzi/blob/main/README.md)

**A voice assistant based on Qwen3-Omni, supporting voice cloning ([OpenVoice](https://github.com/myshell-ai/OpenVoice)) to customize the assistant's voice. No installation required, just a single ~18MB executable file. All chat audio is saved locally.**

**基于Qwen3-Omni的语音助手，支持声音克隆（[OpenVoice](https://github.com/myshell-ai/OpenVoice)），实现自定义助手的声音，无需安装，仅一个~18M可执行文件，聊天语音均保存在本地。**

## 👑 特点
- 💪 单个可执行文件（~18M），无需安装
- 🎙 支持声音克隆，自定义助手的声音
- 🔐 隐私安全，所有聊天语音都存储在本地
- 👄 支持Qwen3-Omni的49种不同声音
- 🎨 声音克隆支持多种格式，mp4、mp3、wav等

## 🚀 快速开始
**目录结构**
```
你的路径
├─ gouzi          # 单个可执行文件
├─ config.txt     # 参数文件，填写模型、api-key、api地址、prompt
├─ chat-log       # 聊天记录的保存路径
└─ checkpoints_v2 # OpenVoice的模型文件（可选，声音克隆要用）
     └─ converter # -M参数指定这个路径，默认./checkpoints_v2/converter
          ├─ config.json
          └─ checkpoint.pth
```
**1. 下载预编译的可执行文件**

[latest release](https://github.com/jingangdidi/gouzi/releases)

**2. 下载OpenVoice模型（可选，声音克隆要用）**

[checkpoints_v2](https://myshell-public-repo-host.s3.amazonaws.com/openvoice/checkpoints_v2_0417.zip)

**3. 准备config.txt**

填写模型、api key、api地址、prompt等，参考[config_template.txt](https://github.com/jingangdidi/gouzi/blob/main/config_template.txt)

**4. 开启服务**
```
./gouzi
```
开启服务后便可通过麦克风与助手进行聊天，注意嘈杂环境下可能会将噪音发送给模型。

## 😁 使用示例
**1. 指定模型助手的声音**

使用第4个声音Chelsie，这是不使用声音克隆，模型本身支持的声音
```
gouzi -v 3
```
**2. 查看模型本省支持的声音**

打印显示模型支持的所有声音
```
gouzi -V
```
**3. 自定义要克隆的声音，支持mp3、wav、mp4等多种声音格式**

助手的声音将变为target_voice.wav的声音
```
gouzi -T target_voice.wav
```
**4. 播放语音助手的声音前，可以先播放自己的刚说的内容**

就像发送微信语音后，再播放自己听一遍
```
gouzi -P
```
**5. 指定uuid，继续之前的聊天**
每个对话都会有一个uuid
```
gouzi -u 19c5f1e2-0da6-4e7b-a982-d2d5e73e9fa3
```
**6. 使用config.txt内自定义的prompt**

使用config.txt种自己填写的第一个prompt
```
gouzi -p 1
```
**7. 停顿多长时间表示说完了**

单位毫秒，默认2000ms，即2秒
```
gouzi -s 5000
```
**8. 声音灵敏度，长度短于该阈值的声音将被视为噪音，比如键盘按键的声音**

单位毫秒，默认100ms
```
gouzi -t 200
```

## 📚 结果文件
每个对话的音频文件都会保存在输出路径下相应uuid文件夹中，关闭服务时，程序会自动将每个对话的所有音频文件合并为一个音频文件，用户与助手的音频会间隔1秒。
```
某个对话uuid文件夹
├─ 2026-01-18_17-55-19.log     # 对话记录
├─ user-1.wav                  # 用户的第1个问题
├─ assistant-1.wav             # 语音助手的回答
├─ assistant_voice_clone-1.wav # 声音克隆的语音助手回答
├─ user-2.wav                  # 用户的第2个问题
├─ assistant-2.wav             # 语音助手的回答
├─ assistant_voice_clone-2.wav # 声音克隆的语音助手回答
├─ all_in_one.wav              # 用户声音和原始助手声音按照顺序合并
└─ all_in_one_voice_clone.wav  # 用户声音和声音克隆的助手声音按照顺序合并
```

## 🛠 从源码编译
- **默认不使用声音克隆**
```
git clone https://github.com/jingangdidi/voice_clone.git
cd voice_clone
cargo build --release
```
- **基于cpu的声音克隆**
```
cargo build --release --features voice_clone_cpu
```
- **基于cuda的声音克隆**
```
cargo build --release --features voice_clone_cuda
```
- **基于metal的声音克隆**
```
cargo build --release --features voice_clone_metal
```

## 🚥 命令行参数
```
Usage: gouzi [-c <config>] [-u <uuid>] [-p <prompt>] [-T <tone>] [-M <model>] [-v <voice>] [-V] [-s <silence-threshold>] [-t <min-speech-time>] [-m <maxage>] [-P] [-o <outpath>]

server for audio assistant

Options:
  -c, --config             config file, contain api_key, endpoint, model name
  -u, --uuid               previous uuid
  -p, --prompt             prompt index
  -T, --tone               voice clone tone color file
  -M, --model              openvoice model path, default: ./checkpoints_v2/converter
  -v, --voice              voice, support: 0-48
  -V, --voice-show         show all voices
  -s, --silence-threshold  the duration (in milliseconds) of silence after which speech is considered to have ended. Default: 2000ms
  -t, --min-speech-time    the minimum duration (in milliseconds) of a speech segment to be considered valid. Speech shorter than this threshold will be ignored. Default: 100ms
  -m, --maxage             chat max age since last query, default: 1DAY, support: SECOND, MINUTE, HOUR, DAY, WEEK
  -P, --play-user-audio    play user input audio
  -o, --outpath            output path, default: ./chat-log
  -h, --help               display usage information
```

## 📝 config.txt
```
(
    voice: "Cherry",         // 语音助手的声音
    silence_threshold: 2000, // 停顿多长时间表示说完了，单位毫秒，默认2000
    min_speech_time: 100,    // 声音灵敏度，长度短于该阈值的声音将被视为噪音，单位毫秒，默认100
    play_user_audio: true,   // 是否播放用户自己的语音
    outpath: "./chat-log",   // 聊天记录的保存路径，默认./chat-log
    model_config: [
        ModelGroup(
            provider: "Qwen",  # 不能重复
            api_key: "sk-xxx", # 必填
            endpoint: "https://dashscope.aliyuncs.com/compatible-mode/v1",
            models: [
                Model(
                    name: "qwen3-omni-flash-2025-12-01", # 模型名称，目前只支持qwen3-omni系列
                    pricing: "(in: 0.0158/k(0~32k), out: 0.0626/k(0~32k))",
                    discription: "Qwen-Omni 模型能够接收文本、图片、音频、视频等多种模态的组合输入，并生成文本或语音形式的回复，提供多种拟人音色，支持多语言和方言的语音输出，可应用于文本创作、视觉识别、语音助手等场景。上下文65,536，最大输入49,152，最大输出16,384",
                    group: "Qwen",
                    is_default: true,
                    is_cot: false,
                )
            ]
        )
    ],
    prompts: [
        Prompt(
            name: "audio assistant",
            content: "你是一位友好、专业且响应迅速的语音助手。你的任务是理解用户自然语言指令，提供准确、简洁、符合语境的回应，并在必要时主动引导用户完成操作。",
        )
    ]
)
```

## ⏰ 更新记录
- [2026.01.?] release [v0.1.0](https://github.com/jingangdidi/gouzi/releases/tag/v0.1.0)
