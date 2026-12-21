// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! SQLite 完整 schema 与迁移基线，对齐 TS `packages/core/src/database/schema.gen.ts`。
//!
//! TS 侧 90 个增量 migration 在数据库文件里只体现为最终的 41 张表和 33 个索引。
//! Rust 首次建库时直接执行最终结构，并把全部 TS migration id 写入 `migration` 表，
//! 这样同一数据库文件仍能被 TS 侧识别为已迁移到最新版本。

pub(super) const MIGRATION_TABLE: &str =
    "CREATE TABLE IF NOT EXISTS migration (id TEXT PRIMARY KEY, time_completed INTEGER NOT NULL);";

pub(super) const SCHEMA_SQL: &str = r#"
CREATE TABLE `account_state` ( `id` integer PRIMARY KEY, `active_account_id` text, `active_org_id` text, CONSTRAINT `fk_account_state_active_account_id_account_id_fk` FOREIGN KEY (`active_account_id`) REFERENCES `account`(`id`) ON DELETE SET NULL );
CREATE TABLE `account` ( `id` text PRIMARY KEY, `email` text NOT NULL, `url` text NOT NULL, `access_token` text NOT NULL, `refresh_token` text NOT NULL, `token_expiry` integer, `time_created` integer NOT NULL, `time_updated` integer NOT NULL );
CREATE TABLE `control_account` ( `email` text NOT NULL, `url` text NOT NULL, `access_token` text NOT NULL, `refresh_token` text NOT NULL, `token_expiry` integer, `active` integer NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `control_account_pk` PRIMARY KEY(`email`, `url`) );
CREATE TABLE `credential` ( `id` text PRIMARY KEY, `integration_id` text, `label` text NOT NULL, `value` text NOT NULL, `connector_id` text, `method_id` text, `active` integer, `time_created` integer NOT NULL, `time_updated` integer NOT NULL );
CREATE TABLE `event_sequence` ( `aggregate_id` text PRIMARY KEY, `seq` integer NOT NULL, `owner_id` text );
CREATE TABLE `event` ( `id` text PRIMARY KEY, `aggregate_id` text NOT NULL, `seq` integer NOT NULL, `created` integer DEFAULT 0 NOT NULL, `type` text NOT NULL, `data` text NOT NULL, CONSTRAINT `fk_event_aggregate_id_event_sequence_aggregate_id_fk` FOREIGN KEY (`aggregate_id`) REFERENCES `event_sequence`(`aggregate_id`) ON DELETE CASCADE );
CREATE TABLE `job` ( `notification_id` text PRIMARY KEY, `id` text NOT NULL, `session_id` text NOT NULL, `child_session_id` text, `kind` text NOT NULL, `title` text, `status` text NOT NULL, `output` text, `error` text, `recovery` text NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL );
CREATE TABLE `knowledge_chunk` ( `id` integer PRIMARY KEY AUTOINCREMENT, `library_id` text NOT NULL, `path` text NOT NULL, `ordinal` integer NOT NULL, `text` text NOT NULL, `embedding` blob, `embed_version` text, CONSTRAINT `fk_knowledge_chunk_library_id_knowledge_library_id_fk` FOREIGN KEY (`library_id`) REFERENCES `knowledge_library`(`id`) ON DELETE CASCADE );
CREATE TABLE `knowledge_discard` ( `library_id` text NOT NULL, `reason` text NOT NULL, `path` text NOT NULL, `name` text NOT NULL, `matched` text, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `knowledge_discard_pk` PRIMARY KEY(`library_id`, `reason`, `path`), CONSTRAINT `fk_knowledge_discard_library_id_knowledge_library_id_fk` FOREIGN KEY (`library_id`) REFERENCES `knowledge_library`(`id`) ON DELETE CASCADE );
CREATE TABLE `knowledge_document` ( `library_id` text NOT NULL, `path` text NOT NULL, `name` text NOT NULL, `kind` text NOT NULL, `size` integer NOT NULL, `hash` text NOT NULL, `signature` text DEFAULT '' NOT NULL, `length` integer DEFAULT 0 NOT NULL, `root` text DEFAULT '' NOT NULL, `source` text DEFAULT '' NOT NULL, `label` text, `folder` text, `favorite` integer DEFAULT false NOT NULL, `opened_at` integer, `deleted_at` integer, `flag_reason` text, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `knowledge_document_pk` PRIMARY KEY(`library_id`, `path`), CONSTRAINT `fk_knowledge_document_library_id_knowledge_library_id_fk` FOREIGN KEY (`library_id`) REFERENCES `knowledge_library`(`id`) ON DELETE CASCADE );
CREATE TABLE `knowledge_document_text` ( `library_id` text NOT NULL, `path` text NOT NULL, `text` text NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `knowledge_document_text_pk` PRIMARY KEY(`library_id`, `path`), CONSTRAINT `fk_knowledge_document_text_library_id_knowledge_library_id_fk` FOREIGN KEY (`library_id`) REFERENCES `knowledge_library`(`id`) ON DELETE CASCADE );
CREATE TABLE `knowledge_folder` ( `library_id` text NOT NULL, `path` text NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `knowledge_folder_pk` PRIMARY KEY(`library_id`, `path`), CONSTRAINT `fk_knowledge_folder_library_id_knowledge_library_id_fk` FOREIGN KEY (`library_id`) REFERENCES `knowledge_library`(`id`) ON DELETE CASCADE );
CREATE TABLE `knowledge_library` ( `id` text PRIMARY KEY, `name` text NOT NULL, `description` text, `status` text DEFAULT 'empty' NOT NULL, `document_count` integer DEFAULT 0 NOT NULL, `chunk_count` integer DEFAULT 0 NOT NULL, `indexed_at` integer, `favorite` integer DEFAULT false NOT NULL, `opened_at` integer, `stat_scanned` integer DEFAULT 0 NOT NULL, `stat_kept` integer DEFAULT 0 NOT NULL, `stat_duplicates` integer DEFAULT 0 NOT NULL, `stat_similar` integer DEFAULT 0 NOT NULL, `stat_skipped` integer DEFAULT 0 NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL );
CREATE TABLE `knowledge_source` ( `library_id` text NOT NULL, `path` text NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `knowledge_source_pk` PRIMARY KEY(`library_id`, `path`), CONSTRAINT `fk_knowledge_source_library_id_knowledge_library_id_fk` FOREIGN KEY (`library_id`) REFERENCES `knowledge_library`(`id`) ON DELETE CASCADE );
CREATE TABLE `project_knowledge` ( `project_id` text NOT NULL, `library_id` text NOT NULL, `time_created` integer NOT NULL, CONSTRAINT `project_knowledge_pk` PRIMARY KEY(`project_id`, `library_id`), CONSTRAINT `fk_project_knowledge_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE, CONSTRAINT `fk_project_knowledge_library_id_knowledge_library_id_fk` FOREIGN KEY (`library_id`) REFERENCES `knowledge_library`(`id`) ON DELETE CASCADE );
CREATE TABLE `kv` ( `key` text PRIMARY KEY, `value` text NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL );
CREATE TABLE `memory_log` ( `seq` integer PRIMARY KEY AUTOINCREMENT, `session_id` text, `scope` text NOT NULL, `query` text NOT NULL, `mode` text NOT NULL, `channels` text NOT NULL, `trigger_hits` text NOT NULL, `vector_hits` text NOT NULL, `lexical_hits` text NOT NULL, `injected` text NOT NULL, `skipped` text NOT NULL, `injected_chars` integer NOT NULL, `time_created` integer NOT NULL );
CREATE TABLE `memory_source` ( `memory_id` text NOT NULL, `kind` text NOT NULL, `ref` text NOT NULL, CONSTRAINT `memory_source_pk` PRIMARY KEY(`memory_id`, `kind`, `ref`) );
CREATE TABLE `memory` ( `id` text NOT NULL, `version` integer NOT NULL, `scope` text NOT NULL, `type` text NOT NULL, `status` text NOT NULL, `text` text NOT NULL, `tags` text NOT NULL, `tokens` text NOT NULL, `text_hash` text NOT NULL, `embedding` blob, `embed_version` text, `superseded_by` text, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `memory_pk` PRIMARY KEY(`id`, `version`) );
CREATE TABLE `memory_token` ( `token` text NOT NULL, `memory_id` text NOT NULL, `scope` text NOT NULL, CONSTRAINT `memory_token_pk` PRIMARY KEY(`token`, `memory_id`) );
CREATE TABLE `memory_trigger` ( `text` text NOT NULL, `memory_id` text NOT NULL, CONSTRAINT `memory_trigger_pk` PRIMARY KEY(`text`, `memory_id`) );
CREATE TABLE `permission` ( `id` text PRIMARY KEY, `project_id` text NOT NULL, `action` text NOT NULL, `resource` text NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `fk_permission_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE );
CREATE TABLE `project_directory` ( `project_id` text NOT NULL, `directory` text NOT NULL, `type` text, `strategy` text, `time_created` integer NOT NULL, CONSTRAINT `project_directory_pk` PRIMARY KEY(`project_id`, `directory`), CONSTRAINT `fk_project_directory_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE );
CREATE TABLE `project` ( `id` text PRIMARY KEY, `worktree` text NOT NULL, `vcs` text, `name` text, `icon_url` text, `icon_url_override` text, `icon_color` text, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, `time_initialized` integer, `time_active` integer DEFAULT 0 NOT NULL, `time_archived` integer, `time_trashed` integer, `sandboxes` text NOT NULL, `commands` text, `prompt` text );
CREATE TABLE `schedule` ( `id` text PRIMARY KEY, `session_id` text, `name` text, `action` text NOT NULL, `check` text, `when` text NOT NULL, `tz` text NOT NULL, `status` text DEFAULT 'active' NOT NULL, `next_due_at` integer, `ends_at` integer, `remaining_runs` integer, `run_count` integer DEFAULT 0 NOT NULL, `checks` integer DEFAULT 0 NOT NULL, `failures` integer DEFAULT 0 NOT NULL, `last_fired_at` integer, `last_message_id` text, `last_outcome` text, `retry_at` integer, `state` text, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `fk_schedule_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE );
CREATE TABLE `blob_ref` ( `session_id` text NOT NULL, `message_id` text NOT NULL, `hash` text NOT NULL, `seq` integer NOT NULL, CONSTRAINT `blob_ref_pk` PRIMARY KEY(`session_id`, `message_id`, `hash`), CONSTRAINT `fk_blob_ref_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE, CONSTRAINT `fk_blob_ref_hash_blob_hash_fk` FOREIGN KEY (`hash`) REFERENCES `blob`(`hash`) ON DELETE CASCADE );
CREATE TABLE `blob` ( `hash` text PRIMARY KEY, `mime` text NOT NULL, `bytes` integer NOT NULL, `width` integer, `height` integer, `data` blob NOT NULL, `time_created` integer NOT NULL );
CREATE TABLE `context_delivery` ( `session_id` text NOT NULL, `entry` text NOT NULL, `text_hash` text NOT NULL, `epoch` integer NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `context_delivery_pk` PRIMARY KEY(`session_id`, `entry`) );
CREATE TABLE `context_lineage` ( `session_id` text NOT NULL, `epoch` integer NOT NULL, `prefix_version` integer NOT NULL, `parent_version` integer, `bump_reason` text NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `fk_context_lineage_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE );
CREATE TABLE `context_snapshot` ( `session_id` text PRIMARY KEY, `epoch` integer NOT NULL, `prefix_version` integer NOT NULL, `parent_version` integer, `bump_reason` text NOT NULL, `baseline_epoch` integer NOT NULL, `agent_id` text NOT NULL, `model_id` text DEFAULT '' NOT NULL, `pending_advance` integer DEFAULT false NOT NULL, `parts` text NOT NULL, `tools` text DEFAULT '[]' NOT NULL, `baseline` text DEFAULT '[]' NOT NULL, CONSTRAINT `fk_context_snapshot_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE );
CREATE TABLE `instruction_blob` ( `hash` text PRIMARY KEY, `value` text );
CREATE TABLE `instruction_entry` ( `session_id` text NOT NULL, `key` text NOT NULL, `value` text, `removed` integer DEFAULT false NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `instruction_entry_pk` PRIMARY KEY(`session_id`, `key`), CONSTRAINT `fk_instruction_entry_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE );
CREATE TABLE `instruction_state` ( `session_id` text PRIMARY KEY, `epoch_start` integer NOT NULL, `through_seq` integer NOT NULL, `initial_values` text NOT NULL, `current_values` text NOT NULL, `notified_values` text DEFAULT '{}' NOT NULL, `notice_seq` text DEFAULT '{}' NOT NULL, CONSTRAINT `fk_instruction_state_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE );
CREATE TABLE `mcp_instruction` ( `session_id` text NOT NULL, `server` text NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, CONSTRAINT `mcp_instruction_pk` PRIMARY KEY(`session_id`, `server`), CONSTRAINT `fk_mcp_instruction_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE );
CREATE TABLE `session_inbox` ( `id` text PRIMARY KEY, `session_id` text NOT NULL, `type` text NOT NULL, `payload` text NOT NULL, `delivery` text NOT NULL, `enqueued_seq` integer NOT NULL, `time_created` integer NOT NULL, CONSTRAINT `fk_session_inbox_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE );
CREATE TABLE `session_message` ( `id` text PRIMARY KEY, `session_id` text NOT NULL, `type` text NOT NULL, `seq` integer NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, `data` text NOT NULL, CONSTRAINT `fk_session_message_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE );
CREATE TABLE `session_part` ( `message_id` text NOT NULL, `session_id` text NOT NULL, `ordinal` integer NOT NULL, `type` text NOT NULL, `call_id` text, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, `data` text NOT NULL, CONSTRAINT `session_part_pk` PRIMARY KEY(`message_id`, `ordinal`), CONSTRAINT `fk_session_part_message_id_session_message_id_fk` FOREIGN KEY (`message_id`) REFERENCES `session_message`(`id`) ON DELETE CASCADE, CONSTRAINT `fk_session_part_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE );
CREATE TABLE `session` ( `id` text PRIMARY KEY, `project_id` text NOT NULL, `workspace_id` text, `parent_id` text, `subagent` integer, `fork_session_id` text, `fork_boundary` text, `slug` text NOT NULL, `directory` text NOT NULL, `path` text, `title` text, `version` text NOT NULL, `share_url` text, `summary_additions` integer, `summary_deletions` integer, `summary_files` integer, `summary_diffs` text, `metadata` text, `cost` real DEFAULT 0 NOT NULL, `tokens_input` integer DEFAULT 0 NOT NULL, `tokens_output` integer DEFAULT 0 NOT NULL, `tokens_reasoning` integer DEFAULT 0 NOT NULL, `tokens_cache_read` integer DEFAULT 0 NOT NULL, `tokens_cache_write` integer DEFAULT 0 NOT NULL, `stat_turns` integer, `stat_steps` integer, `stat_model_time` integer, `stat_tool_time` integer, `stat_output_tokens` integer, `stat_context_tokens` integer, `revert` text, `permission` text, `prompt` text, `agent` text, `model` text, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, `time_busy` integer, `time_idle` integer, `time_viewed` integer, `idle_outcome` text, `time_compacting` integer, `time_archived` integer, `time_trashed` integer, `time_pinned` integer, `time_suspended` integer, `resume_attempts` integer DEFAULT 0 NOT NULL, CONSTRAINT `fk_session_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE );
CREATE TABLE `session_turn_diff` ( `session_id` text NOT NULL, `from_message_id` text NOT NULL, `time_created` integer NOT NULL, `time_updated` integer NOT NULL, `data` text NOT NULL, CONSTRAINT `session_turn_diff_pk` PRIMARY KEY(`session_id`, `from_message_id`), CONSTRAINT `fk_session_turn_diff_session_id_session_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session`(`id`) ON DELETE CASCADE );
CREATE TABLE `workspace` ( `id` text PRIMARY KEY, `provider` text NOT NULL, `binding` text, `created_at` integer NOT NULL, `last_used_at` integer NOT NULL );
CREATE TABLE `worktree` ( `project_id` text NOT NULL, `directory` text NOT NULL, `strategy` text, `time_created` integer NOT NULL, CONSTRAINT `worktree_pk` PRIMARY KEY(`project_id`, `directory`), CONSTRAINT `fk_worktree_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE );
CREATE UNIQUE INDEX `event_aggregate_seq_idx` ON `event` (`aggregate_id`,`seq`);
CREATE INDEX `event_aggregate_type_seq_idx` ON `event` (`aggregate_id`,`type`,`seq`);
CREATE INDEX `job_session_idx` ON `job` (`session_id`);
CREATE INDEX `job_child_session_idx` ON `job` (`child_session_id`);
CREATE INDEX `job_id_idx` ON `job` (`id`);
CREATE INDEX `knowledge_chunk_library_idx` ON `knowledge_chunk` (`library_id`);
CREATE INDEX `memory_log_time_idx` ON `memory_log` (`time_created`);
CREATE INDEX `memory_log_session_idx` ON `memory_log` (`session_id`);
CREATE INDEX `memory_source_lookup_idx` ON `memory_source` (`kind`,`ref`);
CREATE INDEX `memory_scope_status_idx` ON `memory` (`scope`,`status`,`time_updated`);
CREATE INDEX `memory_scope_hash_idx` ON `memory` (`scope`,`text_hash`);
CREATE INDEX `memory_token_memory_idx` ON `memory_token` (`memory_id`);
CREATE INDEX `memory_token_scope_idx` ON `memory_token` (`scope`,`memory_id`);
CREATE INDEX `memory_trigger_memory_idx` ON `memory_trigger` (`memory_id`);
CREATE UNIQUE INDEX `permission_project_action_resource_idx` ON `permission` (`project_id`,`action`,`resource`);
CREATE INDEX `schedule_session_idx` ON `schedule` (`session_id`);
CREATE INDEX `schedule_due_idx` ON `schedule` (`next_due_at`) WHERE "schedule"."status" = 'active' and "schedule"."next_due_at" is not null;
CREATE INDEX `blob_ref_hash_idx` ON `blob_ref` (`hash`);
CREATE INDEX `blob_ref_session_seq_idx` ON `blob_ref` (`session_id`,`seq`);
CREATE INDEX `context_delivery_session_epoch_idx` ON `context_delivery` (`session_id`,`epoch`);
CREATE UNIQUE INDEX `context_lineage_session_prefix_version_idx` ON `context_lineage` (`session_id`,`prefix_version`);
CREATE INDEX `session_inbox_session_delivery_seq_idx` ON `session_inbox` (`session_id`,`delivery`,`enqueued_seq`);
CREATE UNIQUE INDEX `session_inbox_session_enqueued_seq_idx` ON `session_inbox` (`session_id`,`enqueued_seq`);
CREATE UNIQUE INDEX `session_message_session_seq_idx` ON `session_message` (`session_id`,`seq`);
CREATE INDEX `session_message_session_type_seq_idx` ON `session_message` (`session_id`,`type`,`seq`);
CREATE INDEX `session_message_session_time_created_id_idx` ON `session_message` (`session_id`,`time_created`,`id`);
CREATE INDEX `session_message_time_created_idx` ON `session_message` (`time_created`);
CREATE INDEX `session_part_session_message_idx` ON `session_part` (`session_id`,`message_id`,`ordinal`);
CREATE INDEX `session_project_idx` ON `session` (`project_id`);
CREATE INDEX `session_workspace_idx` ON `session` (`workspace_id`);
CREATE INDEX `session_parent_idx` ON `session` (`parent_id`);
CREATE INDEX `session_time_suspended_idx` ON `session` (`time_suspended`) WHERE "session"."time_suspended" is not null;
CREATE INDEX `session_time_trashed_idx` ON `session` (`time_trashed`) WHERE "session"."time_trashed" is not null;
"#;

/// TS `migration.gen.ts` 中的全部 migration id，顺序保持一致。
pub(super) const MIGRATION_IDS: &[&str] = &[
    "20260127222353_familiar_lady_ursula",
    "20260211171708_add_project_commands",
    "20260213144116_wakeful_the_professor",
    "20260225215848_workspace",
    "20260227213759_add_session_workspace_id",
    "20260228203230_blue_harpoon",
    "20260303231226_add_workspace_fields",
    "20260309230000_move_org_to_state",
    "20260312043431_session_message_cursor",
    "20260323234822_events",
    "20260410174513_workspace-name",
    "20260413175956_chief_energizer",
    "20260423070820_add_icon_url_override",
    "20260427172553_slow_nightmare",
    "20260428004200_add_session_path",
    "20260501142318_next_venus",
    "20260504145000_add_sync_owner",
    "20260507164347_add_workspace_time",
    "20260510033149_session_usage",
    "20260511000411_data_migration_state",
    "20260511173437_session-metadata",
    "20260601010001_normalize_storage_paths",
    "20260601202201_amazing_prowler",
    "20260602002951_lowly_union_jack",
    "20260602182828_add_project_directories",
    "20260603001617_session_message_projection_indexes",
    "20260603040000_session_message_projection_order",
    "20260603141458_session_input_inbox",
    "20260603160727_jittery_ezekiel_stane",
    "20260604172448_event_sourced_session_input",
    "20260605003541_add_session_context_snapshot",
    "20260605042240_add_context_epoch_agent",
    "20260611035744_credential",
    "20260611192811_lush_chimera",
    "20260612174303_project_dir_strategy",
    "20260622142730_simplify_session_context_epoch",
    "20260622170816_reset_v2_session_state",
    "20260622202450_simplify_session_input",
    "20260804233008_loose_psylocke",
    "20260805200742_import_legacy_credentials",
    "20260808023530_workspace_domain",
    "20260811161259_execution_claim_attempts",
    "20260812181746_session_inbox",
    "20260812213948_worktree",
    "20260819222447_session_viewed_state",
    "20260823191254_nullable_workspace_binding",
    "20260910120000_clear_v1_session_permission",
    "20260923013825_project_time_active",
    "20261007190000_azure_cli_external_credential",
    "20261010180456_project_time_archived",
    "20261024002554_session_allowance",
    "20261024175301_drop_session_allowance",
    "20261025123711_blob",
    "20261025154125_drop_session_pending",
    "20261026223005_schedule",
    "20261029002625_session_part",
    "20261029073502_session_time_busy",
    "20261029165540_schedule_checks",
    "20261030054400_job",
    "20261104090306_project_prompt",
    "20261104092314_session_prompt",
    "20261106034142_knowledge",
    "20261123124837_gifted_skreet",
    "20261124064714_session_subagent",
    "20261124093000_session_subagent_creator_reset",
    "20261125160339_memory_subsystem",
    "20261125170739_memory_extract",
    "20261126120000_session_turn_diff",
    "20261126130000_session_stats",
    "20261126170000_drop_memory_extract_log",
    "20261127060717_slimy_abomination",
    "20261127072426_puzzling_logan",
    "20261127085418_sloppy_sunset_bain",
    "20261127124727_chubby_nightshade",
    "20261128120320_context_snapshot_baseline",
    "20261128150251_lumpy_magik",
    "20261128194412_spicy_the_enforcers",
    "20261130120000_short_memory_ids",
    "20261203121038_knowledge-chunk-embedding",
    "20261204170150_notice-seq",
    "20261204205918_mcp-instruction",
    "20261205164024_breezy_electro",
    "20261205171436_magenta_vengeance",
    "20261206081028_knowledge-library-state",
    "20261207131836_knowledge-document-text",
    "20261212134311_little_the_hood",
    "20261212150000_inbox-delivery-kinbox",
    "20261214081451_bright_mephistopheles",
    "20261215090000_rename_session",
    "20261216235000_clear_turn_diff",
];
