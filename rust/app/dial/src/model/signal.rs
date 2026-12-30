//! Shared receiver labels. Unknown channel names suppress the count,
//! not the codec or the sample rate.
use std::fmt::Write;

fn channel_layout(channels: &[String]) -> Option<(usize, usize)> {
    let mut count = 0;
    let mut sub = 0;
    for name in channels {
        match name.as_str() {
            "LFE" => sub = 1,
            "FL" | "C" | "FR" | "SL" | "SR" | "SB" | "SBL" | "SBR" => count += 1,
            _ => return None,
        }
    }
    (count > 0).then_some((count, sub))
}
pub fn append_audio(text: &mut String, codec: &str, channels: &[String], sample_rate: &str) {
    if codec.is_empty() {
        return;
    }
    text.push_str(codec);
    if let Some((count, sub)) = channel_layout(channels) {
        write!(text, "  {count}.{sub}").expect("write to string");
    }
    if !sample_rate.is_empty() {
        text.push_str("  ");
        text.push_str(sample_rate);
    }
}
pub fn append_hdmi(text: &mut String, resolution: &str, range: &str) {
    text.push_str(resolution);
    if !resolution.is_empty() && !range.is_empty() {
        text.push(' ');
    }
    text.push_str(range);
}
pub fn hdmi(resolution: &str, range: &str) -> String {
    let mut text = String::new();
    append_hdmi(&mut text, resolution, range);
    text
}
