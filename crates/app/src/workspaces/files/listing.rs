// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 文件树状态机（`tree-machine.ts` 的事件转移与目录列举副作用）。

use std::collections::{BTreeMap, HashSet};

use super::node::FileNode;
use super::state::{
    DIRECTORY_LIST_TIMEOUT_MS, DirectoryState, FileTreeEffect, FileTreeEvent, FileTreeState,
    FileTreeTransition, tree_key,
};

/// 文件树唯一的状态转移函数。不匹配当前状态的事件返回原状态且无副作用。
pub fn transition_file_tree(state: FileTreeState, event: FileTreeEvent) -> FileTreeTransition {
    let FileTreeState::Active {
        epoch,
        issued,
        nodes,
        dirs,
    } = state
    else {
        return unchanged(FileTreeState::Disposed);
    };

    if matches!(event, FileTreeEvent::Disposed) {
        return changed(FileTreeState::Disposed, Vec::new());
    }

    if matches!(event, FileTreeEvent::Reset) {
        if is_pristine(&nodes, &dirs) {
            return unchanged(FileTreeState::Active {
                epoch,
                issued,
                nodes,
                dirs,
            });
        }
        let mut fresh_dirs = BTreeMap::new();
        fresh_dirs.insert(
            String::new(),
            DirectoryState::Idle { expanded: true },
        );
        return changed(
            FileTreeState::Active {
                epoch: epoch + 1,
                issued,
                nodes: BTreeMap::new(),
                dirs: fresh_dirs,
            },
            Vec::new(),
        );
    }

    match event {
        FileTreeEvent::Disposed => changed(FileTreeState::Disposed, Vec::new()),
        FileTreeEvent::Reset => {
            if is_pristine(&nodes, &dirs) {
                return unchanged(FileTreeState::Active {
                    epoch,
                    issued,
                    nodes,
                    dirs,
                });
            }
            let mut fresh_dirs = BTreeMap::new();
            fresh_dirs.insert(String::new(), DirectoryState::Idle { expanded: true });
            changed(
                FileTreeState::Active {
                    epoch: epoch + 1,
                    issued,
                    nodes: BTreeMap::new(),
                    dirs: fresh_dirs,
                },
                Vec::new(),
            )
        }
        FileTreeEvent::ListRequested { dir, force } => {
            let current_expanded = dirs.get(&dir).is_some_and(|e| e.expanded());
            let entry = dirs.get(&dir).cloned();
            match entry {
                None
                | Some(DirectoryState::Idle { .. })
                | Some(DirectoryState::Failed { .. }) => {
                    start_listing(epoch, issued, nodes, dirs, dir, |attempt| {
                        DirectoryState::Loading {
                            expanded: current_expanded,
                            attempt,
                            dirty: false,
                        }
                    })
                }
                Some(DirectoryState::Ready { expanded, children }) => {
                    if !force {
                        return unchanged(FileTreeState::Active {
                            epoch,
                            issued,
                            nodes,
                            dirs,
                        });
                    }
                    start_listing(epoch, issued, nodes, dirs, dir, move |attempt| {
                        DirectoryState::Refreshing {
                            expanded,
                            children,
                            attempt,
                            dirty: false,
                        }
                    })
                }
                Some(DirectoryState::Loading {
                    expanded,
                    attempt,
                    dirty,
                }) => {
                    if !force || dirty {
                        return unchanged(FileTreeState::Active {
                            epoch,
                            issued,
                            nodes,
                            dirs,
                        });
                    }
                    with_directory(
                        epoch,
                        issued,
                        nodes,
                        dirs,
                        dir,
                        DirectoryState::Loading {
                            expanded,
                            attempt,
                            dirty: true,
                        },
                    )
                }
                Some(DirectoryState::Refreshing {
                    expanded,
                    children,
                    attempt,
                    dirty,
                }) => {
                    if !force || dirty {
                        return unchanged(FileTreeState::Active {
                            epoch,
                            issued,
                            nodes,
                            dirs,
                        });
                    }
                    with_directory(
                        epoch,
                        issued,
                        nodes,
                        dirs,
                        dir,
                        DirectoryState::Refreshing {
                            expanded,
                            children,
                            attempt,
                            dirty: true,
                        },
                    )
                }
            }
        }
        FileTreeEvent::DirExpanded { dir, list } => {
            let entry = dirs.get(&dir).cloned();
            let needs_list = list
                && matches!(
                    entry.as_ref(),
                    None | Some(DirectoryState::Idle { .. }) | Some(DirectoryState::Failed { .. })
                );
            if needs_list {
                return start_listing(epoch, issued, nodes, dirs, dir, |attempt| {
                    DirectoryState::Loading {
                        expanded: true,
                        attempt,
                        dirty: false,
                    }
                });
            }
            if entry.as_ref().is_some_and(|e| e.expanded()) {
                return unchanged(FileTreeState::Active {
                    epoch,
                    issued,
                    nodes,
                    dirs,
                });
            }
            let next = entry
                .as_ref()
                .map(|e| e.set_expanded(true))
                .unwrap_or(DirectoryState::Idle { expanded: true });
            with_directory(epoch, issued, nodes, dirs, dir, next)
        }
        FileTreeEvent::DirCollapsed { dir } => {
            let entry = dirs.get(&dir).cloned();
            if entry.as_ref().is_some_and(|e| !e.expanded()) {
                return unchanged(FileTreeState::Active {
                    epoch,
                    issued,
                    nodes,
                    dirs,
                });
            }
            let next = entry
                .as_ref()
                .map(|e| e.set_expanded(false))
                .unwrap_or(DirectoryState::Idle { expanded: false });
            with_directory(epoch, issued, nodes, dirs, dir, next)
        }
        FileTreeEvent::ListLoaded {
            dir,
            attempt,
            nodes: listed,
        } => {
            let Some(entry) = dirs.get(&dir).cloned() else {
                return unchanged(FileTreeState::Active {
                    epoch,
                    issued,
                    nodes,
                    dirs,
                });
            };
            if !entry.is_loading() || entry.busy_attempt().map(|(a, _)| a) != Some(attempt) {
                return unchanged(FileTreeState::Active {
                    epoch,
                    issued,
                    nodes,
                    dirs,
                });
            }
            apply_listing(epoch, issued, nodes, dirs, &dir, &entry, listed)
        }
        FileTreeEvent::ListFailed {
            dir,
            attempt,
            error,
        } => finish_listing(epoch, issued, nodes, dirs, &dir, attempt, Some(error)),
        FileTreeEvent::ListTimedOut { dir, attempt } => {
            finish_listing(epoch, issued, nodes, dirs, &dir, attempt, None)
        }
    }
}

fn start_listing(
    epoch: u32,
    issued: u32,
    nodes: BTreeMap<String, FileNode>,
    mut dirs: BTreeMap<String, DirectoryState>,
    dir: String,
    make: impl FnOnce(u32) -> DirectoryState,
) -> FileTreeTransition {
    let attempt = issued + 1;
    dirs.insert(dir.clone(), make(attempt));
    FileTreeTransition {
        state: FileTreeState::Active {
            epoch,
            issued: attempt,
            nodes,
            dirs,
        },
        effects: vec![list_effect(&dir, attempt)],
    }
}

fn with_directory(
    epoch: u32,
    issued: u32,
    nodes: BTreeMap<String, FileNode>,
    mut dirs: BTreeMap<String, DirectoryState>,
    dir: String,
    entry: DirectoryState,
) -> FileTreeTransition {
    dirs.insert(dir, entry);
    changed(
        FileTreeState::Active {
            epoch,
            issued,
            nodes,
            dirs,
        },
        Vec::new(),
    )
}

fn list_effect(dir: &str, attempt: u32) -> FileTreeEffect {
    FileTreeEffect::List {
        dir: dir.to_string(),
        attempt,
        timeout_ms: DIRECTORY_LIST_TIMEOUT_MS,
    }
}

fn changed(state: FileTreeState, effects: Vec<FileTreeEffect>) -> FileTreeTransition {
    FileTreeTransition { state, effects }
}

fn unchanged(state: FileTreeState) -> FileTreeTransition {
    FileTreeTransition {
        state,
        effects: Vec::new(),
    }
}

fn is_pristine(
    nodes: &BTreeMap<String, FileNode>,
    dirs: &BTreeMap<String, DirectoryState>,
) -> bool {
    nodes.is_empty()
        && dirs.len() == 1
        && matches!(
            dirs.get(""),
            Some(DirectoryState::Idle { expanded: true })
        )
}

fn apply_listing(
    epoch: u32,
    issued: u32,
    mut nodes: BTreeMap<String, FileNode>,
    mut dirs: BTreeMap<String, DirectoryState>,
    dir: &str,
    entry: &DirectoryState,
    listed: Vec<FileNode>,
) -> FileTreeTransition {
    let children: Vec<String> = listed.iter().map(|node| node.path.clone()).collect();
    let by_path: BTreeMap<String, FileNode> = listed
        .iter()
        .map(|node| (node.path.clone(), node.clone()))
        .collect();
    let previous: Vec<String> = entry.children().unwrap_or(&[]).to_vec();
    let removed: HashSet<&str> = previous
        .iter()
        .map(String::as_str)
        .filter(|path| !by_path.contains_key(*path))
        .collect();
    let pruned_roots: Vec<String> = previous
        .iter()
        .filter(|path| {
            nodes.get(*path).is_some_and(FileNode::is_directory)
                && !by_path
                    .get(*path)
                    .is_some_and(FileNode::is_directory)
        })
        .map(|path| tree_key(path))
        .collect();

    let pruned = |path: &str| {
        let key = tree_key(path);
        pruned_roots
            .iter()
            .any(|root| key == *root || key.starts_with(&format!("{root}/")))
    };

    nodes.retain(|path, _| !removed.contains(path.as_str()) && !pruned(path));
    for node in listed {
        nodes.insert(node.path.clone(), node);
    }
    dirs.retain(|path, _| path.as_str() == dir || !pruned(path));

    let expanded = entry.expanded();
    let dirty = entry.busy_attempt().is_some_and(|(_, dirty)| dirty);
    if !dirty {
        dirs.insert(
            dir.to_string(),
            DirectoryState::Ready {
                expanded,
                children,
            },
        );
        return changed(
            FileTreeState::Active {
                epoch,
                issued,
                nodes,
                dirs,
            },
            Vec::new(),
        );
    }

    let attempt = issued + 1;
    dirs.insert(
        dir.to_string(),
        DirectoryState::Refreshing {
            expanded,
            children,
            attempt,
            dirty: false,
        },
    );
    FileTreeTransition {
        state: FileTreeState::Active {
            epoch,
            issued: attempt,
            nodes,
            dirs,
        },
        effects: vec![list_effect(dir, attempt)],
    }
}

#[allow(clippy::too_many_arguments)]
fn finish_listing(
    epoch: u32,
    issued: u32,
    nodes: BTreeMap<String, FileNode>,
    mut dirs: BTreeMap<String, DirectoryState>,
    dir: &str,
    attempt: u32,
    error: Option<String>,
) -> FileTreeTransition {
    let Some(entry) = dirs.get(dir).cloned() else {
        return unchanged(FileTreeState::Active {
            epoch,
            issued,
            nodes,
            dirs,
        });
    };
    let Some((current_attempt, dirty)) = entry.busy_attempt() else {
        return unchanged(FileTreeState::Active {
            epoch,
            issued,
            nodes,
            dirs,
        });
    };
    if current_attempt != attempt {
        return unchanged(FileTreeState::Active {
            epoch,
            issued,
            nodes,
            dirs,
        });
    }

    // 排队的重载先跑：引发它的变更可能已经修复了这个目录。
    if dirty {
        let next_attempt = issued + 1;
        let next = match entry {
            DirectoryState::Loading { expanded, .. } => DirectoryState::Loading {
                expanded,
                attempt: next_attempt,
                dirty: false,
            },
            DirectoryState::Refreshing {
                expanded,
                children,
                ..
            } => DirectoryState::Refreshing {
                expanded,
                children,
                attempt: next_attempt,
                dirty: false,
            },
            other => other,
        };
        dirs.insert(dir.to_string(), next);
        return FileTreeTransition {
            state: FileTreeState::Active {
                epoch,
                issued: next_attempt,
                nodes,
                dirs,
            },
            effects: vec![list_effect(dir, next_attempt)],
        };
    }

    // 失败的刷新保留已有条目；首次列举失败才进入 Failed 并提示错误。
    if let DirectoryState::Refreshing {
        expanded, children, ..
    } = &entry
    {
        dirs.insert(
            dir.to_string(),
            DirectoryState::Ready {
                expanded: *expanded,
                children: children.clone(),
            },
        );
        return changed(
            FileTreeState::Active {
                epoch,
                issued,
                nodes,
                dirs,
            },
            Vec::new(),
        );
    }

    let expanded = entry.expanded();
    let message = error.clone().unwrap_or_default();
    dirs.insert(
        dir.to_string(),
        DirectoryState::Failed { expanded, error },
    );
    FileTreeTransition {
        state: FileTreeState::Active {
            epoch,
            issued,
            nodes,
            dirs,
        },
        effects: vec![FileTreeEffect::NotifyError { message }],
    }
}
