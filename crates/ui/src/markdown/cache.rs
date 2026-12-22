// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Markdown 解析结果与行内布局的跨帧缓存。
//!
//! GPUI 每次绘制都会重新执行视图的 `render`，把解析与布局结果缓存下来，
//! 让已渲染过的内容在滚动和动画帧中不再重复解析。

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use super::ast::Block;
use super::block;
use super::rich::LayoutCache;

const MAX_ENTRIES: usize = 512;
const MAX_BYTES: usize = 2 * 1024 * 1024;

pub(super) struct CachedMarkdown {
    pub(super) blocks: Vec<Block<'static>>,
    pub(super) layouts: LayoutCache,
}

struct Entry {
    markdown: Rc<CachedMarkdown>,
    bytes: usize,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<String, Entry>,
    order: VecDeque<String>,
    bytes: usize,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// 取一段 Markdown 的解析结果；超过容量上限的单段文本直接解析、不入缓存。
pub(super) fn get(text: &str) -> Rc<CachedMarkdown> {
    let hit = CACHE.with(|cell| {
        cell.borrow()
            .entries
            .get(text)
            .map(|entry| entry.markdown.clone())
    });
    if let Some(markdown) = hit {
        return markdown;
    }
    let blocks = block::parse_blocks(text)
        .into_iter()
        .map(Block::into_owned)
        .collect();
    let markdown = Rc::new(CachedMarkdown {
        blocks,
        layouts: LayoutCache::new(),
    });
    let bytes = text.len();
    if bytes <= MAX_BYTES {
        CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            cache.order.push_back(text.to_owned());
            cache.bytes += bytes;
            cache.entries.insert(
                text.to_owned(),
                Entry {
                    markdown: markdown.clone(),
                    bytes,
                },
            );
            while cache.order.len() > MAX_ENTRIES || cache.bytes > MAX_BYTES {
                let Some(oldest) = cache.order.pop_front() else {
                    break;
                };
                if let Some(removed) = cache.entries.remove(&oldest) {
                    cache.bytes -= removed.bytes;
                }
            }
        });
    }
    markdown
}
