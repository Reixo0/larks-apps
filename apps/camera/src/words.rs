//! Camera's words in Simplified Chinese, by their English
//! (`larks_look::words`).

pub static CHINESE: &[(&str, &str)] = &[
    // Taking photos.
    ("{seconds} s", "{seconds} 秒"),
    ("Developing", "正在处理"),
    ("Developing {count} photos", "正在处理 {count} 张照片"),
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
