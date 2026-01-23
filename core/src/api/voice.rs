use std::sync::{Arc, Mutex};

use cpal::{
    traits::{
        DeviceTrait,
        HostTrait,
        StreamTrait,
    },
    SampleFormat,
};
use tokio::sync::mpsc::{
    Sender,
    Receiver,
};
use tracing::{event, Level};

use voice_clone_lib::error::MyError;

//use crate::error::MyError;

/// capture audio from microphone, convert audio data to base64, send base64 by channel
pub async fn start_audio_capture(tx: Sender<Vec<f32>>, mut rx_start: Receiver<bool>) -> Result<(cpal::Stream, u32, u16), MyError> {
    let start_capture = Arc::new(Mutex::new(true));
    let start_capture_clone = Arc::clone(&start_capture);

    tokio::spawn(async move {
        while let Some(new_start) = rx_start.recv().await {
            let mut guard = start_capture_clone.lock().unwrap();
            *guard = new_start;
        }
    });

    // 1. initialise the Host
    let host = cpal::default_host();
    // https://docs.rs/cpal/0.16.0/cpal/platform/struct.Host.html#method.default_input_device
    let device = match host.default_input_device() {
        Some(d) => d,
        None => return Err(MyError::OtherError{info: "No default input device available".to_string()})
    };
    event!(Level::INFO, "Using default input device: {}", device.name().map_err(|e| MyError::RetrieveDeviceNameError{error: e})?);

    // 2. get stream config
    let config = match device
        .supported_input_configs().map_err(|e| MyError::RetrieveSupportedStreamConfigError{error: e})?
        .find(|range| {
            range.channels() == 1 // mono
                && range.sample_format() == SampleFormat::F32
                && 24000 >= range.min_sample_rate().0
                && 24000 <= range.max_sample_rate().0
        }) {
            Some(supported_config_range) => {
                match supported_config_range.try_with_sample_rate(cpal::SampleRate(24000)) {
                    Some(config) => config,
                    None => device.default_input_config().map_err(|e| MyError::GetDefaultStreamConfigError{error: e})?,
                }
            },
            None => device.default_input_config().map_err(|e| MyError::GetDefaultStreamConfigError{error: e})?,
    };

    // 2. The default input stream format for the device.
    // https://docs.rs/cpal/0.16.0/cpal/platform/struct.Device.html#method.default_input_config
    //let config = device.default_input_config().map_err(|e| MyError::GetDefaultStreamConfigError{error: e})?;
    let sample_rate: u32 = config.sample_rate().0;
    event!(Level::INFO, "capture audio sample rate: {}", sample_rate);
    let channels: u16 = config.channels();
    event!(Level::INFO, "capture audio sample channels: {}", channels);

    // 3. create stream
    // https://docs.rs/cpal/0.16.0/cpal/struct.SupportedStreamConfig.html#method.sample_format
    // https://docs.rs/cpal/0.16.0/cpal/platform/struct.Device.html#method.build_input_stream
    let stream = match config.sample_format() {
        SampleFormat::F32 => device.build_input_stream(
            &config.into(),
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                let start_capture = {
                    let guard = start_capture.lock().unwrap();
                    *guard
                };
                if start_capture {
                    //println!("32");
                    // 将数据复制到新的 Vec 中并发送
                    // try_send 用于非异步上下文，如果通道满了，它会返回错误
                    // 在这里我们简单地丢弃错误（即丢弃一帧音频），避免阻塞音频线程
                    let _ = tx.try_send(data.to_vec());
                }
            },
            move |err| event!(Level::ERROR, "audio stream f32: {}", err),
            None,
        ).map_err(|e| MyError::BuildInputStreamError{error: e})?,
        SampleFormat::I16 => device.build_input_stream(
            &config.into(),
            move |data: &[i16], _: &cpal::InputCallbackInfo| {
                let start_capture = {
                    let guard = start_capture.lock().unwrap();
                    *guard
                };
                if start_capture {
                    //println!("16");
                    // 将 i16 数据归一化到 f32 [-1.0, 1.0] 范围
                    let f32_data: Vec<f32> = data
                        .iter()
                        .map(|&sample| f32::from(sample) / i16::MAX as f32)
                        .collect();
                    let _ = tx.try_send(f32_data);
                }
            },
            move |err| event!(Level::ERROR, "audio stream i16: {}", err),
            None,
        ).map_err(|e| MyError::BuildInputStreamError{error: e})?,
        sample_format => return Err(MyError::OtherError{info: format!("Unsupported sample format {}", sample_format)}),
    };

    // 4. start stream
    stream.play().map_err(|e| MyError::PlayInputStreamError{error: e})?;
    event!(Level::INFO, "Audio capture started");

    Ok((stream, sample_rate, channels))
}

/// supported voice: qwen3-omni-flash-2025-12-01
/// https://help.aliyun.com/zh/model-studio/qwen-omni#39e5f4f2afpgr
#[derive(Clone, Debug)]
pub struct Voice {
    pub voice:       String,
    pub name:        String,
    pub description: String,
}

impl Voice {
    /// new Voice
    fn new(voice: &str, name: &str, description: &str) -> Self {
        Self {
            voice:       voice.to_string(),
            name:        name.to_string(),
            description: description.to_string(),
        }
    }

    /// init all supported voices
    pub fn init_all_voices() -> Vec<Self> {
        vec![
            Voice::new("Cherry",      "芊悦", "阳光积极、亲切自然小姐姐"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250211/tixcef/cherry.wav
            Voice::new("Serena",      "苏瑶", "温柔小姐姐"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250211/bxokea/serena.wav
            Voice::new("Ethan",       "晨煦", "标准普通话，带部分北方口音。阳光、温暖、活力、朝气"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250211/emaqdp/ethan.wav
            Voice::new("Chelsie",     "千雪", "二次元虚拟女友"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250211/vnpxgw/chelsie.wav
            Voice::new("Momo",        "茉兔", "撒娇搞怪，逗你开心"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/rvzrcx/Momo.wav
            Voice::new("Vivian",      "十三", "拽拽的、可爱的小暴躁"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/eetwkj/Vivian.wav
            Voice::new("Moon",        "月白", "率性帅气的月白"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/bcaqju/Moon.wav
            Voice::new("Maia",        "四月", "知性与温柔的碰撞"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/fewawx/Maia.wav
            Voice::new("Kai",         "凯", "耳朵的一场SPA"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/maiqbf/Kai.wav
            Voice::new("Nofish",      "不吃鱼", "不会翘舌音的设计师"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250915/dqpkml/Nofish.wav
            Voice::new("Bella",       "萌宝", "喝酒不打醉拳的小萝莉"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/optibu/Bella.wav
            Voice::new("Jennifer",    "詹妮弗", "品牌级、电影质感般美语女声"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/fejjiv/Jennifer.wav
            Voice::new("Ryan",        "甜茶", "节奏拉满，戏感炸裂，真实与张力共舞"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/wsytum/Ryan.wav
            Voice::new("Katerina",    "卡捷琳娜", "御姐音色，韵律回味十足"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/fschpb/Katerina.wav
            Voice::new("Aiden",       "艾登", "精通厨艺的美语大男孩"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/hgxtqi/Aiden.wav
            Voice::new("Eldric Sage", "沧明子", "沉稳睿智的老者，沧桑如松却心明如镜"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/hbvhwj/Eldric+Sage.wav
            Voice::new("Mia",         "乖小妹", "温顺如春水，乖巧如初雪"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/gpvlix/Mia.wav
            Voice::new("Mochi",       "沙小弥", "聪明伶俐的小大人，童真未泯却早慧如禅"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/zapcpe/Mochi.wav
            Voice::new("Bellona",     "燕铮莺", "声音洪亮，吐字清晰，人物鲜活，听得人热血沸腾；金戈铁马入梦来，字正腔圆间尽显千面人声的江湖"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/wztwli/Bellona.wav
            Voice::new("Vincent",     "田叔", "一口独特的沙哑烟嗓，一开口便道尽了千军万马与江湖豪情"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/skfrkq/Vincent.wav
            Voice::new("Bunny",       "萌小姬", "“萌属性”爆棚的小萝莉"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/aswewm/Bunny.wav
            Voice::new("Neil",        "阿闻", "平直的基线语调，字正腔圆的咬字发音，这就是最专业的新闻主持人"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/ucmfkt/Neil.wav
            Voice::new("Elias",       "墨讲师", "既保持学科严谨性，又通过叙事技巧将复杂知识转化为可消化的认知模块"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/rhbvqx/Elias.wav
            Voice::new("Arthur",      "徐大爷", "被岁月和旱烟浸泡过的质朴嗓音，不疾不徐地摇开了满村的奇闻异事"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/ynqwyu/Arthur.wav
            Voice::new("Nini",        "邻家妹妹", "糯米糍一样又软又黏的嗓音，那一声声拉长了的“哥哥”，甜得能把人的骨头都叫酥了"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/lppeba/Nini.wav
            Voice::new("Ebona",       "诡婆婆", "她的低语像一把生锈的钥匙，缓慢转动你内心最深处的幽暗角落——那里藏着所有你不敢承认的童年阴影与未知恐惧"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/gocxwf/Ebona.wav
            Voice::new("Seren",       "小婉", "温和舒缓的声线，助你更快地进入睡眠，晚安，好梦"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/xlksoe/Seren.wav
            Voice::new("Pip",         "顽屁小孩", "调皮捣蛋却充满童真的他来了，这是你记忆中的小新吗"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/gqxoub/Pip.wav
            Voice::new("Stella",      "少女阿月", "平时是甜到发腻的迷糊少女音，但在喊出“代表月亮消灭你”时，瞬间充满不容置疑的爱与正义"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/azikxr/Stella.wav
            Voice::new("Bodega",      "博德加", "热情的西班牙大叔"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/jxnuap/Bodega.wav
            Voice::new("Sonrisa",     "索尼莎", "热情开朗的拉美大姐"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/uywoxb/Sonrisa.wav
            Voice::new("Alek",        "阿列克", "一开口，是战斗民族的冷，也是毛呢大衣下的暖"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/wtklus/Alek.wav
            Voice::new("Dolce",       "多尔切", "慵懒的意大利大叔"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/pirhim/Dolce.wav
            Voice::new("Sohee",       "素熙", "温柔开朗，情绪丰富的韩国欧尼"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/wwphft/Sohee.wav
            Voice::new("Ono Anna",    "小野杏", "鬼灵精怪的青梅竹马"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/mvfbxy/Ono+Anna.wav
            Voice::new("Lenn",        "莱恩", "理性是底色，叛逆藏在细节里——穿西装也听后朋克的德国青年"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/arnzdt/Lenn.wav
            Voice::new("Emilien",     "埃米尔安", "浪漫的法国大哥哥"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/qltlde/Emilien.wav
            Voice::new("Andre",       "安德雷", "声音磁性，自然舒服、沉稳男生"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/hhfogy/Andre.wav
            Voice::new("Radio Gol",   "拉迪奥·戈尔", "足球诗人Rádio Gol！今天我要用名字为你们解说足球。"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20251120/vnezxq/Radio+Gol.wav
            Voice::new("Jada",        "上海-阿珍", "风风火火的沪上阿姐"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250910/qjfmmi/Jada.wav
            Voice::new("Dylan",       "北京-晓东", "北京胡同里长大的少年"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250910/ultaxm/Dylan.wav
            Voice::new("Li",          "南京-老李", "耐心的瑜伽老师"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250916/frgdes/Li.wav
            Voice::new("Marcus",      "陕西-秦川", "面宽话短，心实声沉——老陕的味道"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250910/dwnnrg/Marcus.wav
            Voice::new("Roy",         "闽南-阿杰", "诙谐直爽、市井活泼的台湾哥仔形象"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250910/stsfsz/Roy.wav
            Voice::new("Peter",       "天津-李彼得", "天津相声，专业捧哏"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250910/twvnsp/Peter.wav
            Voice::new("Sunny",       "四川-晴儿", "甜到你心里的川妹子"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250910/jtrktt/Sunny.wav
            Voice::new("Eric",        "四川-程川", "一个跳脱市井的四川成都男子"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250910/qhbznw/Eric.wav
            Voice::new("Rocky",       "粤语-阿强", "幽默风趣的阿强，在线陪聊"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250910/kfxxgp/Rocky.wav
            Voice::new("Kiki",        "粤语-阿清", "甜美的港妹闺蜜"), // https://help-static-aliyun-doc.aliyuncs.com/file-manage-files/zh-CN/20250910/qwinef/KiKi.wav
        ]
    }
}
