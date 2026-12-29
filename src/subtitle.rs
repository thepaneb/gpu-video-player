use std::path::Path;

#[derive(Clone, Debug)]
pub struct SubtitleCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

pub fn load_srt(path: &Path) -> Vec<SubtitleCue> {
    let Ok(content) = std::fs::read_to_string(path) else { return Vec::new(); };
    parse_srt(&content)
}

pub fn parse_srt(content: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let normalized = content.replace("\r\n", "\n");
    let blocks: Vec<&str> = normalized.split("\n\n").collect();
    for block in blocks {
        let lines: Vec<&str> = block.lines().collect();
        if lines.len() < 2 { continue; }
        // find timing line
        let timing_idx = lines.iter().position(|l| l.contains("-->"));
        let Some(ti) = timing_idx else { continue; };
        let Some((start, end)) = parse_timing(lines[ti]) else { continue; };
        let text = lines[(ti+1)..].join("\n").trim().to_string();
        if !text.is_empty() {
            cues.push(SubtitleCue { start_ms: start, end_ms: end, text });
        }
    }
    cues
}

fn parse_timing(line: &str) -> Option<(u64, u64)> {
    let parts: Vec<&str> = line.split("-->").collect();
    if parts.len() < 2 { return None; }
    let start = parse_ts(parts[0].trim())?;
    let end = parse_ts(parts[1].trim().split_whitespace().next().unwrap_or(""))?;
    Some((start, end))
}

fn parse_ts(s: &str) -> Option<u64> {
    // 00:00:01,234 or 00:00:01.234
    let s = s.replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 { return None; }
    let h: u64 = parts[0].trim().parse().ok()?;
    let m: u64 = parts[1].trim().parse().ok()?;
    let sec_parts: Vec<&str> = parts[2].trim().split('.').collect();
    let sec: u64 = sec_parts.get(0)?.parse().ok()?;
    let ms: u64 = if sec_parts.len() > 1 {
        let ms_str = format!("{:0<3}", sec_parts[1]);
        ms_str[..3].parse().ok()?
    } else { 0 };
    Some(h*3600000 + m*60000 + sec*1000 + ms)
}

pub fn active_cue<'a>(cues: &'a [SubtitleCue], pts_ms: u64) -> Option<&'a SubtitleCue> {
    cues.iter().find(|c| pts_ms >= c.start_ms && pts_ms <= c.end_ms)
}

pub fn find_srt_for_video(video: &Path) -> Option<std::path::PathBuf> {
    let stem = video.file_stem()?.to_str()?;
    let dir = video.parent()?;
    let p = dir.join(format!("{}.srt", stem));
    if p.exists() { return Some(p); }
    let p = dir.join(format!("{}.ass", stem));
    if p.exists() { return Some(p); }
    None
}

