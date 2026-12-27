use super::benchmark_task::BenchmarkTaskRepository;
use crate::models::domain::agent_kind::AgentKind;
use crate::models::domain::benchmark_task::{
    BenchmarkAgentResult, BenchmarkResults, BenchmarkTrial, BenchmarkTrialDetail,
};
use crate::models::domain::task::{TaskPermissions, TaskStatus};
use sea_orm::{ConnectionTrait, DatabaseBackend, DbErr, Statement, TransactionTrait};

impl BenchmarkTaskRepository {
    /// Read one consistent snapshot while workers are committing trial outcomes.
    /// Project large payloads only for the inspected trial on this page.
    pub(crate) async fn results(
        &self,
        id: &str,
        page: u32,
        inspect: Option<&str>,
    ) -> Result<Option<BenchmarkResults>, DbErr> {
        let tx = self.database.begin().await?;
        let header = tx
            .query_one_raw(Statement::from_sql_and_values(
                DatabaseBackend::Sqlite,
                "SELECT b.name, v.number, t.status, bt.completion_reason, bt.cancel_requested,
                    p.file_access, p.command_execution,
                    (SELECT COUNT(*) FROM benchmark_task_cases WHERE task_id = t.id) AS case_count
             FROM tasks t
             JOIN benchmark_tasks bt ON bt.task_id = t.id
             JOIN benchmark_versions v ON v.id = bt.version_id
             JOIN benchmarks b ON b.id = v.benchmark_id
             JOIN task_permissions p ON p.task_id = t.id
             WHERE t.id = ?",
                [id.into()],
            ))
            .await?;
        let Some(header) = header else {
            tx.commit().await?;
            return Ok(None);
        };
        let profiles = tx.query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "SELECT a.id, a.agent_kind,
                    json_extract(bt.request_json, '$.runOptions.profiles[' || a.position || '].model') AS model,
                    COUNT(*) AS total,
                    COUNT(*) FILTER (WHERE e.phase = 'finished') AS finished,
                    COUNT(*) FILTER (WHERE v.verdict = 'passed') AS passed
             FROM benchmark_task_agents a
             JOIN benchmark_tasks bt ON bt.task_id = a.task_id
             JOIN benchmark_case_executions e ON e.task_agent_id = a.id AND e.task_id = a.task_id
             LEFT JOIN benchmark_evaluations v ON v.execution_id = e.id
             WHERE a.task_id = ?
             GROUP BY a.id ORDER BY a.position",
            [id.into()],
        )).await?;
        let rows = tx
            .query_all_raw(Statement::from_sql_and_values(
                DatabaseBackend::Sqlite,
                "SELECT e.id, e.task_agent_id, c.name, e.attempt, e.phase,
                    COALESCE(v.verdict, e.termination_reason, e.phase) AS status,
                    CASE WHEN e.id = ?1 THEN json_extract(c.content_json, '$.prompt') END AS prompt,
                    CASE WHEN e.id = ?1 THEN e.response_text END AS response,
                    CASE WHEN e.id = ?1 THEN v.report_json END AS report,
                    CASE WHEN e.id = ?1 THEN e.metrics_json END AS metrics
             FROM benchmark_case_executions e
             JOIN benchmark_task_cases tc ON tc.id = e.task_case_id
             JOIN benchmark_cases c ON c.id = tc.case_id
             JOIN benchmark_task_agents a ON a.id = e.task_agent_id
             LEFT JOIN benchmark_evaluations v ON v.execution_id = e.id
             WHERE e.task_id = ?2
             ORDER BY tc.position, a.position, e.attempt
             LIMIT 20 OFFSET ?3",
                [inspect.into(), id.into(), (i64::from(page) * 20).into()],
            ))
            .await?;
        tx.commit().await?;

        let mut agents = Vec::with_capacity(profiles.len());
        for row in profiles {
            agents.push(BenchmarkAgentResult {
                id: row.try_get("", "id")?,
                kind: AgentKind::parse(&row.try_get::<String>("", "agent_kind")?)
                    .ok_or_else(|| DbErr::Custom("Invalid benchmark agent".into()))?,
                model: row.try_get("", "model")?,
                passed: row.try_get("", "passed")?,
                finished: row.try_get("", "finished")?,
                total: row.try_get("", "total")?,
            });
        }
        let mut trials = Vec::with_capacity(rows.len());
        for row in rows {
            let trial_id: String = row.try_get("", "id")?;
            let detail = if inspect == Some(&trial_id) {
                Some(BenchmarkTrialDetail {
                    prompt: row.try_get("", "prompt")?,
                    response: row.try_get("", "response")?,
                    report: row
                        .try_get::<Option<String>>("", "report")?
                        .map(|report| serde_json::from_str(&report))
                        .transpose()
                        .map_err(|error| DbErr::Json(error.to_string()))?,
                    metrics: row
                        .try_get::<Option<String>>("", "metrics")?
                        .map(|metrics| serde_json::from_str(&metrics))
                        .transpose()
                        .map_err(|error| DbErr::Json(error.to_string()))?,
                })
            } else {
                None
            };
            trials.push(BenchmarkTrial {
                id: trial_id,
                agent_id: row.try_get("", "task_agent_id")?,
                case: row.try_get("", "name")?,
                attempt: row.try_get("", "attempt")?,
                phase: row.try_get("", "phase")?,
                status: row.try_get("", "status")?,
                detail,
            });
        }
        Ok(Some(BenchmarkResults {
            id: id.to_owned(),
            name: header.try_get("", "name")?,
            status: TaskStatus::parse(&header.try_get::<String>("", "status")?)
                .ok_or_else(|| DbErr::Custom("Invalid task status".into()))?,
            version_number: header.try_get("", "number")?,
            case_count: header.try_get("", "case_count")?,
            completion_reason: header.try_get("", "completion_reason")?,
            cancel_requested: header.try_get("", "cancel_requested")?,
            permissions: TaskPermissions::parse(
                &header.try_get::<String>("", "file_access")?,
                &header.try_get::<String>("", "command_execution")?,
            )
            .ok_or_else(|| DbErr::Custom("Invalid benchmark permissions".into()))?,
            trial_count: agents.iter().map(|agent| agent.total).sum(),
            agents,
            trials,
        }))
    }
}
