//! Camera's words in Simplified Chinese, by their English
//! (`larks_look::words`).

pub static CHINESE: &[(&str, &str)] = &[
    // Taking photos.
    ("{seconds} s", "{seconds} 秒"),
    ("Photo settings", "照片设置"),
    ("Flash", "闪光灯"),
    ("Timer", "定时器"),
    ("Grid", "网格"),
    ("Off", "关闭"),
    ("Auto", "自动"),
    ("On", "开启"),
    ("Camera can't record videos yet", "相机暂时无法录制视频"),
];

#[cfg(test)]
mod tests {
    #[test]
    fn table_is_sound() {
        assert_eq!(
            larks_look::words::faults(super::CHINESE),
            Vec::<String>::new()
        );
    }
}
