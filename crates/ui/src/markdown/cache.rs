// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 已冻结 Markdown 块的解析与行内布局缓存。
//!
//! 缓存以块内容双指纹为键、按字节配额做 LRU；流式尾部块不写入这里，
//! 因此持续增长的输出不会挤掉历史消息的解析结果。

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use super::ast::Block;
use super::block;
use super::rich::LayoutCache;

/// 单块超过该大小直接按源切片解析，避免把超大代码块复制进缓存。
pub(super) const MAX_BLOCK_BYTES: usize = 256 * 1024;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 1024;
/// 命中时只追加访问记录，记录数超过水位时压缩掉过期记录。
const ORDER_SLACK: usize = 4;
const ORDER_MIN: usize = 64;

pub(super) struct CachedBlock {
    pub(super) blocks: Vec<Block<'static>>,
    pub(super) layouts: LayoutCache,
}

impl CachedBlock {
    pub(super) fn new(blocks: Vec<Block<'static>>) -> Self {
        Self {
            blocks,
            layouts: LayoutCache::new(),
        }
    }
}

/// 块内容指纹：两个独立 64 位哈希加长度，碰撞概率可忽略。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct BlockKey {
    first: u64,
    second: u64,
    len: usize,
}

/// 在块冻结时计算一次指纹，渲染阶段直接查表而不再扫描整块文本。
pub(super) fn block_key(slice: &str) -> BlockKey {
    let mut first = 0xcbf2_9ce4_8422_2325u64;
    let mut second = 0x9e37_79b9_7f4a_7c15u64;
    for &byte in slice.as_bytes() {
        first ^= u64::from(byte);
        first = first.wrapping_mul(0x0000_0100_0000_01b3);
        second = second.wrapping_add(u64::from(byte).wrapping_add(1));
        second ^= second >> 27;
        second = second.wrapping_mul(0x0000_0100_0000_01b3);
    }
    BlockKey {
        first,
        second,
        len: slice.len(),
    }
}

struct Entry {
    block: Rc<CachedBlock>,
    bytes: usize,
    stamp: u64,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<BlockKey, Entry>,
    /// 按访问时间递增的记录；淘汰时跳过 stamp 已过期的项。
    order: VecDeque<(BlockKey, u64)>,
    stamp: u64,
    bytes: usize,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

fn estimate_bytes(slice_len: usize, blocks: usize) -> usize {
    slice_len
        .saturating_mul(3)
        .saturating_add(blocks.saturating_mul(64))
}

fn next_stamp(cache: &mut Cache) -> u64 {
    cache.stamp = cache.stamp.wrapping_add(1);
    cache.stamp
}

fn trim_order(cache: &mut Cache) {
    let limit = cache
        .entries
        .len()
        .saturating_mul(ORDER_SLACK)
        .max(ORDER_MIN);
    if cache.order.len() <= limit {
        return;
    }
    let entries = &cache.entries;
    cache
        .order
        .retain(|(key, stamp)| entries.get(key).is_some_and(|entry| entry.stamp == *stamp));
}

/// 取一个已冻结块的解析结果；超出预算的单块直接解析但不入缓存。
pub(super) fn get(slice: &str, key: BlockKey) -> Rc<CachedBlock> {
    let hit = CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        let stamp = next_stamp(&mut cache);
        let block = cache.entries.get_mut(&key).map(|entry| {
            entry.stamp = stamp;
            entry.block.clone()
        });
        if block.is_some() {
            cache.order.push_back((key, stamp));
            trim_order(&mut cache);
        }
        block
    });
    if let Some(block) = hit {
        return block;
    }
    let blocks = block::parse_blocks(slice)
        .into_iter()
        .map(Block::into_owned)
        .collect::<Vec<_>>();
    let cached = Rc::new(CachedBlock::new(blocks));
    if slice.len() <= MAX_BLOCK_BYTES {
        let bytes = estimate_bytes(slice.len(), cached.blocks.len());
        CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            let stamp = next_stamp(&mut cache);
            if let Some(old) = cache.entries.insert(
                key,
                Entry {
                    block: cached.clone(),
                    bytes,
                    stamp,
                },
            ) {
                cache.bytes = cache.bytes.saturating_sub(old.bytes);
            }
            cache.bytes = cache.bytes.saturating_add(bytes);
            cache.order.push_back((key, stamp));
            trim_order(&mut cache);
            while cache.entries.len() > MAX_ENTRIES || cache.bytes > MAX_BYTES {
                let Some((old_key, old_stamp)) = cache.order.pop_front() else {
                    break;
                };
                let current = cache
                    .entries
                    .get(&old_key)
                    .is_some_and(|entry| entry.stamp == old_stamp);
                if current && let Some(removed) = cache.entries.remove(&old_key) {
                    cache.bytes = cache.bytes.saturating_sub(removed.bytes);
                }
            }
        });
    }
    cached
}
