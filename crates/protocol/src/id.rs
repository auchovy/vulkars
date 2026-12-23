// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! identifier {
    ($doc:literal, $name:ident) => {
        #[doc = $doc]
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl std::ops::Deref for $name {
            type Target = str;

            fn deref(&self) -> &str {
                &self.0
            }
        }
    };
}

identifier!("会话标识。", SessionId);
identifier!("工作区标识。", WorkspaceId);
identifier!("服务端标识。", ServerId);
identifier!("消息标识。", MessageId);
identifier!("回合标识。", TurnId);
identifier!("权限请求标识。", PermissionId);
identifier!("项目标识。", ProjectId);
identifier!("凭据标识。", CredentialId);
identifier!("插件标识。", PluginId);
identifier!("表单标识。", FormId);
