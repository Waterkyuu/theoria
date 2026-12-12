use super::ErrorMessageKey;

pub(super) fn message(key: ErrorMessageKey) -> &'static str {
    match key {
        ErrorMessageKey::ClaudeNotInstalled => "未找到本地 Claude Code",
        ErrorMessageKey::ClaudeProbeFailed => "无法检查本地 Claude Code 登录状态",
        ErrorMessageKey::ClaudeProtocolFailed => "无法读取本地 Claude Code 事件流",
        ErrorMessageKey::ClaudeNeedsInput => "Claude Code 正在等待用户回答",
        ErrorMessageKey::ClaudeTaskFailed => "Claude Code 未能完成任务",
        ErrorMessageKey::ClaudeTimedOut => "等待 Claude Code 完成任务超时",
        ErrorMessageKey::CodexProbeFailed => "无法检查本地 Codex 登录状态",
        ErrorMessageKey::CodexProtocolFailed => "无法读取本地 Codex 事件流",
        ErrorMessageKey::CodexNeedsInput => "Codex 正在等待用户回答",
        ErrorMessageKey::CodexTaskFailed => "Codex 未能完成任务",
        ErrorMessageKey::CodexModelUnavailable => {
            "当前 Codex 账号无法使用此模型，请切换账号或选择账号支持的模型"
        }
        ErrorMessageKey::CodexTimedOut => "等待 Codex 完成任务超时",
        ErrorMessageKey::OpenCodeNotInstalled => "未找到本地 OpenCode",
        ErrorMessageKey::OpenCodeProbeFailed => "无法检查本地 OpenCode 登录状态",
        ErrorMessageKey::OpenCodeProtocolFailed => "无法读取本地 OpenCode 事件流",
        ErrorMessageKey::OpenCodeNeedsInput => "OpenCode 正在等待用户回答",
        ErrorMessageKey::OpenCodeTaskFailed => "OpenCode 未能完成任务",
        ErrorMessageKey::OpenCodeTimedOut => "等待 OpenCode 完成任务超时",
        ErrorMessageKey::ProcessProbeFailed => "无法读取本地 Agent 运行状态",
        ErrorMessageKey::WorkBuddyNotInstalled => "未找到本地 WorkBuddy",
        ErrorMessageKey::WorkBuddyConfigReadFailed => "无法读取本地 WorkBuddy 模型配置",
        ErrorMessageKey::WorkBuddyProbeFailed => "无法检查本地 WorkBuddy 登录状态",
        ErrorMessageKey::WorkBuddyProtocolFailed => "无法读取本地 WorkBuddy 事件流",
        ErrorMessageKey::WorkBuddyNeedsInput => "WorkBuddy 正在等待用户回答",
        ErrorMessageKey::WorkBuddyTaskFailed => "WorkBuddy 未能完成任务",
        ErrorMessageKey::WorkBuddyTimedOut => "等待 WorkBuddy 完成任务超时",
        ErrorMessageKey::InvalidQuery => "任务内容不能为空且不能超过 16000 个字符",
        #[cfg(feature = "legacy-tauri")]
        ErrorMessageKey::InvalidComparison => "对比记录包含无效或重复的数据",
        #[cfg(feature = "legacy-tauri")]
        ErrorMessageKey::ComparisonDatabaseFailed => "无法访问本地历史对比数据库",
        #[cfg(feature = "legacy-tauri")]
        ErrorMessageKey::ComparisonNotFound => "未找到对应的历史对比记录",
        ErrorMessageKey::InvalidWorkspace => "工作区名称或来源目录无效",
        ErrorMessageKey::WorkspaceDatabaseFailed => "无法访问本地工作区数据库",
        ErrorMessageKey::WorkspaceFilesystemFailed => "无法准备本地工作区目录",
        ErrorMessageKey::InvalidSkill => "技能目录或 SKILL.md 无效",
        ErrorMessageKey::SkillDatabaseFailed => "无法访问本地技能库数据库",
        ErrorMessageKey::SkillFilesystemFailed => "无法复制本地技能目录",
        ErrorMessageKey::TaskDatabaseFailed => "无法访问本地任务历史数据库",
        ErrorMessageKey::InvalidBenchmark => "Benchmark 内容或配置无效",
        ErrorMessageKey::BenchmarkDatabaseFailed => "无法访问本地 Benchmark 数据库",
        ErrorMessageKey::BenchmarkNotFound => "未找到对应的 Benchmark 内容",
        ErrorMessageKey::BenchmarkConflict => "Benchmark 已变更，请重新加载后再保存或发布",
        ErrorMessageKey::BenchmarkMountRequired => "重新评测前需要先挂载这个历史 Benchmark",
        ErrorMessageKey::BenchmarkReadOnly => "此 Benchmark 为只读或已归档",
        ErrorMessageKey::BenchmarkAssetUnavailable => "Benchmark 材料文件不可用",
        ErrorMessageKey::BenchmarkVerifierUnavailable => "所需的 Benchmark 验证环境不可用",
        ErrorMessageKey::InvalidTask => "任务配置无效，需包含 1 到 6 个 Agent 和有效权限",
        ErrorMessageKey::TaskNotFound => "未找到对应的任务记录",
        ErrorMessageKey::TaskPreparationFailed => "无法创建安全且隔离的任务执行目录",
        ErrorMessageKey::TaskResultFailed => "无法收集或保存 Agent 的文件变化",
        ErrorMessageKey::UnsafeWorkspaceLink => "Workspace 中的符号链接超出来源目录：",
        ErrorMessageKey::WorkerFailed => "后台任务意外终止",
    }
}
