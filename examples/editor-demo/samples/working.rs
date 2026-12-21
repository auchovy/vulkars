//! 示例文件：编辑器工作区中修改后的版本（working tree）。
//! 与 base.rs 对比，演示新增、删除、修改三类 diff 行装饰。

use std::path::Path;

#[derive(Clone, Debug)]
pub struct Config {
    pub theme: String,
    pub font_size: f32,
    pub line_numbers: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "Dark Modern".into(),
            font_size: 13.0,
            line_numbers: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Edit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

pub struct Buffer {
    pub text: String,
    pub edits: Vec<Edit>,
}

pub fn parse_config(source: &str) -> Result<Config, String> {
    let mut config = Config::default();
    for line in source.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "theme" => config.theme = value.trim().to_string(),
            "font_size" => {
                config.font_size = value.trim().parse().unwrap_or(13.0);
            }
            "line_numbers" => {
                config.line_numbers = value.trim().parse().unwrap_or(true);
            }
            _ => {}
        }
    }
    Ok(config)
}

pub fn parse_config_strict(source: &str) -> Result<(Config, Vec<String>), String> {
    let mut config = Config::default();
    let mut unknown = Vec::new();
    for line in source.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "theme" => config.theme = value.trim().to_string(),
            "font_size" => {
                config.font_size = value.trim().parse().unwrap_or(13.0);
            }
            "line_numbers" => {
                config.line_numbers = value.trim().parse().unwrap_or(true);
            }
            other => unknown.push(other.to_string()),
        }
    }
    Ok((config, unknown))
}

pub fn apply_edit(buffer: &mut Buffer, edit: Edit) -> Result<(), String> {
    if edit.start > edit.end || edit.end > buffer.text.len() {
        return Err("edit range is out of bounds".into());
    }
    if !buffer.text.is_char_boundary(edit.start) || !buffer.text.is_char_boundary(edit.end) {
        return Err("edit range splits a UTF-8 character".into());
    }
    buffer.text.replace_range(edit.start..edit.end, &edit.text);
    buffer.edits.push(edit);
    Ok(())
}

pub fn summarize(buffer: &Buffer) -> String {
    let words = buffer.text.split_whitespace().count();
    format!(
        "{} bytes, {} words, {} edits",
        buffer.text.len(),
        words,
        buffer.edits.len()
    )
}

pub fn workspace_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "untitled".into())
}

fn main() {
    let config = parse_config("theme=Dark+\nfont_size=14\n").expect("config parses");
    let mut buffer = Buffer {
        text: "fn main() {}".into(),
        edits: Vec::new(),
    };
    let edit = Edit {
        start: 3,
        end: 7,
        text: "hello",
    };
    if apply_edit(&mut buffer, edit).is_ok() {
        println!("{} / {}", config.theme, summarize(&buffer));
    }
}
