use crate::errors::AppError;
use crate::libs::agent::{AgentAdapter, AgentExecutionConfig, AgentSessionRunOutput};
use crate::libs::claude::SystemClaudeAdapter;
use crate::libs::codex::SystemCodexAdapter;
use crate::libs::opencode::SystemOpenCodeAdapter;
use crate::libs::workbuddy::SystemWorkBuddyAdapter;
use crate::models::domain::agent_kind::AgentKind;
use crate::models::domain::benchmark_task::BenchmarkAgentInvocation;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Local providers shared by the picker, Work sessions and Benchmark trials.
#[derive(Clone)]
pub(crate) struct AgentRuntime {
    /// Adapter backed by the watched Codex runtime defaults.
    pub(crate) codex: SystemCodexAdapter,
    /// Adapter backed by the watched Claude settings.
    pub(crate) claude: SystemClaudeAdapter,
}

impl AgentRuntime {
    /// Select the same provider for login, settings and execution.
    pub(crate) fn adapter(&self, kind: AgentKind) -> &dyn AgentAdapter {
        match kind {
            AgentKind::Codex => &self.codex,
            AgentKind::Claude => &self.claude,
            AgentKind::OpenCode => &SystemOpenCodeAdapter,
            AgentKind::WorkBuddy => &SystemWorkBuddyAdapter,
        }
    }
}

/// Applies one Benchmark Case deadline around the shared Agent runtime call.
pub(crate) fn run_benchmark_agent(
    invocation: BenchmarkAgentInvocation,
    runtime: &AgentRuntime,
) -> Result<AgentSessionRunOutput, AppError> {
    run_benchmark_agent_with(invocation, move |invocation, cancelled| {
        runtime.adapter(invocation.agent_kind).run_turn(
            &invocation.prompt,
            &invocation.working_directory,
            AgentExecutionConfig {
                model: invocation.model.as_deref(),
                mode: invocation.mode.as_deref(),
                file_access: Some(&invocation.file_access),
                command_execution: Some(&invocation.command_execution),
            },
            invocation.session_id.as_deref(),
            cancelled,
        )
    })
}

/// Combines Task cancellation with a Case-local deadline without cancelling later matrix cells.
fn run_benchmark_agent_with(
    invocation: BenchmarkAgentInvocation,
    call: impl FnOnce(&BenchmarkAgentInvocation, &AtomicBool) -> Result<AgentSessionRunOutput, AppError>,
) -> Result<AgentSessionRunOutput, AppError> {
    let task_cancelled = invocation.cancellation.clone();
    let call_cancelled = Arc::new(AtomicBool::new(task_cancelled.load(Ordering::Acquire)));
    let timed_out = Arc::new(AtomicBool::new(false));
    let (finished_sender, finished_receiver) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let task_cancellation = task_cancelled.clone();
        let call_cancellation = call_cancelled.clone();
        let timeout_signal = timed_out.clone();
        let timeout = invocation.timeout;
        scope.spawn(move || {
            let deadline = Instant::now() + timeout;
            loop {
                if task_cancellation.load(Ordering::Acquire) {
                    call_cancellation.store(true, Ordering::Release);
                    return;
                }
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    timeout_signal.store(true, Ordering::Release);
                    call_cancellation.store(true, Ordering::Release);
                    return;
                }
                match finished_receiver.recv_timeout(remaining.min(Duration::from_millis(50))) {
                    Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        });
        let result = call(&invocation, &call_cancelled);
        let completion_announced = finished_sender.send(()).is_ok();
        if timed_out.load(Ordering::Acquire) {
            Err(match invocation.agent_kind {
                AgentKind::Codex => AppError::CodexTimedOut,
                AgentKind::Claude => AppError::ClaudeTimedOut,
                AgentKind::OpenCode => AppError::OpenCodeTimedOut,
                AgentKind::WorkBuddy => AppError::WorkBuddyTimedOut,
            })
        } else if !completion_announced && !task_cancelled.load(Ordering::Acquire) {
            Err(AppError::WorkerFailed)
        } else {
            result
        }
    })
}

#[cfg(test)]
mod tests {
    use super::run_benchmark_agent_with;
    use crate::errors::AppError;
    use crate::libs::agent::{AgentSessionRunOutput, AgentTurnOutcome};
    use crate::models::domain::agent_kind::AgentKind;
    use crate::models::domain::agent_run::{AgentRunMetricsCollector, AgentRunOutput};
    use crate::models::domain::benchmark_task::BenchmarkAgentInvocation;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[test]
    fn case_timeout_does_not_cancel_the_parent_task() {
        let task_cancellation = Arc::new(AtomicBool::new(false));
        let invocation = BenchmarkAgentInvocation {
            agent_kind: AgentKind::Codex,
            prompt: "test".to_string(),
            working_directory: PathBuf::from("."),
            model: None,
            mode: None,
            file_access: "read_only".to_string(),
            command_execution: "deny".to_string(),
            session_id: None,
            timeout: Duration::from_millis(5),
            cancellation: task_cancellation.clone(),
        };
        let result = run_benchmark_agent_with(invocation, |_, cancelled| {
            while !cancelled.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            Ok(AgentSessionRunOutput {
                session_id: None,
                outcome: AgentTurnOutcome::Completed,
                output: AgentRunOutput {
                    response: String::new(),
                    metrics: AgentRunMetricsCollector::default().finish(Duration::ZERO),
                },
            })
        });

        assert!(matches!(result, Err(AppError::CodexTimedOut)));
        assert!(!task_cancellation.load(Ordering::Acquire));
    }
}
