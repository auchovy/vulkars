//! 示例文件：编辑器工作区中的 git 基线（HEAD 版本）。
//! 用于演示 Rust 语法高亮与 diff 行装饰。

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
            theme: "Dark+".into(),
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

pub fn apply_edit(buffer: &mut Buffer, edit: Edit) -> Result<(), String> {
    if edit.start > edit.end || edit.end > buffer.text.len() {
        return Err("edit range is out of bounds".into());
    }
    buffer.text.replace_range(edit.start..edit.end, &edit.text);
    buffer.edits.push(edit);
    Ok(())
}

fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

pub fn summarize(buffer: &Buffer) -> String {
    let words = count_words(&buffer.text);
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
