//! 长任务登记表：消费任务的生命周期由 task_id 管理，取消操作协作式
//! 通知任务退出，超时后强制 abort，避免停用插件 / 断连时留下后台任务。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::{mpsc, watch, Mutex};
use tokio::task::JoinHandle;

/// 消费任务控制命令（暂停 / 继续）；停止仍使用取消 watch 信号。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskControl {
    Pause,
    Resume,
}

pub struct TaskEntry {
    pub connection_id: String,
    /// 取消信号（true = 请求任务停止）。任务侧持 watch::Receiver。
    cancel_tx: watch::Sender<bool>,
    /// 暂停 / 继续控制通道；短任务或模拟任务可为 None。
    control_tx: Option<mpsc::UnboundedSender<TaskControl>>,
    join: JoinHandle<()>,
}

pub struct TaskRegistry {
    tasks: Mutex<HashMap<String, TaskEntry>>,
    next_id: AtomicU64,
}

impl Default for TaskRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskRegistry {
    pub fn new() -> Self {
        Self {
            tasks: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    /// 生成带前缀的唯一任务 id（kafka-sidecar 单进程内唯一即可）。
    pub fn next_task_id(&self, prefix: &str) -> String {
        let seq = self.next_id.fetch_add(1, Ordering::Relaxed);
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        format!("{prefix}-{ms}-{seq}")
    }

    /// 清理已经自然结束的任务句柄，避免 active_tasks / 连接占用长期残留。
    fn prune_finished(tasks: &mut HashMap<String, TaskEntry>) {
        tasks.retain(|_, entry| !entry.join.is_finished());
    }

    pub async fn insert(
        &self,
        task_id: String,
        connection_id: String,
        cancel_tx: watch::Sender<bool>,
        control_tx: Option<mpsc::UnboundedSender<TaskControl>>,
        join: JoinHandle<()>,
    ) {
        self.tasks.lock().await.insert(
            task_id,
            TaskEntry {
                connection_id,
                cancel_tx,
                control_tx,
                join,
            },
        );
    }

    pub async fn active_count(&self) -> usize {
        let mut tasks = self.tasks.lock().await;
        Self::prune_finished(&mut tasks);
        tasks.len()
    }

    /// 某连接名下仍在运行的任务 id（删除连接前检查 Consumer 占用）。
    pub async fn active_task_ids_for_connection(&self, connection_id: &str) -> Vec<String> {
        let mut tasks = self.tasks.lock().await;
        Self::prune_finished(&mut tasks);
        let mut ids: Vec<String> = tasks
            .iter()
            .filter(|(_, entry)| entry.connection_id == connection_id)
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// 发送暂停 / 继续命令。
    /// 返回 `None` 表示任务不存在（或已结束），`Some(false)` 表示任务不支持控制。
    pub async fn control(&self, task_id: &str, command: TaskControl) -> Option<bool> {
        let mut tasks = self.tasks.lock().await;
        Self::prune_finished(&mut tasks);
        let entry = tasks.get(task_id)?;
        Some(
            entry
                .control_tx
                .as_ref()
                .is_some_and(|tx| tx.send(command).is_ok()),
        )
    }

    /// 取消单个任务并等待其退出（最多 4s；超时强制 abort）。
    pub async fn cancel(&self, task_id: &str) -> bool {
        let entry = self.tasks.lock().await.remove(task_id);
        let Some(entry) = entry else {
            return false;
        };
        entry.cancel_tx.send_replace(true);
        let mut join = entry.join;
        if tokio::time::timeout(Duration::from_secs(4), &mut join)
            .await
            .is_err()
        {
            // 协作式取消失败说明任务卡在关闭窗口。abort 后等待任务真正
            // 结束（最多再等 1s），确保 active_tasks 不会把已 abort 的
            // JoinHandle 继续计为存活任务。
            join.abort();
            let _ = tokio::time::timeout(Duration::from_secs(1), &mut join).await;
        }
        true
    }

    /// 取消某连接名下的全部任务（disconnect 时调用）。
    pub async fn cancel_for_connection(&self, connection_id: &str) -> usize {
        let ids: Vec<String> = {
            let mut tasks = self.tasks.lock().await;
            Self::prune_finished(&mut tasks);
            tasks
                .iter()
                .filter(|(_, entry)| entry.connection_id == connection_id)
                .map(|(id, _)| id.clone())
                .collect()
        };
        let mut cancelled = 0;
        for id in ids {
            if self.cancel(&id).await {
                cancelled += 1;
            }
        }
        cancelled
    }

    /// 进程退出前释放全部长任务（stdin 关闭 / 宿主停止）。
    pub async fn shutdown_all(&self) -> usize {
        let ids: Vec<String> = {
            let mut tasks = self.tasks.lock().await;
            Self::prune_finished(&mut tasks);
            tasks.keys().cloned().collect()
        };
        let mut cancelled = 0;
        for id in ids {
            if self.cancel(&id).await {
                cancelled += 1;
            }
        }
        cancelled
    }
}
