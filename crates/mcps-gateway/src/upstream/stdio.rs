use std::{
    collections::{HashMap, VecDeque},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};

use mcps_core::types::{CredOwner, Server};
use rmcp::{
    RoleClient,
    service::{ClientLifecycleMode, ClientServiceExt, RunningService},
    transport::child_process::{TokioChildProcess, process_wrap::tokio::CommandWrap},
};
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    sync::{Mutex, RwLock},
};
use uuid::Uuid;

use crate::{
    GatewayError, Result,
    upstream::{McpsClientHandler, dispatch_peer_rpc, map_init_error},
};

const IDLE_TTL: Duration = Duration::from_mins(15);
const STDERR_CAP: usize = 200;

struct StdioProcess {
    service: RunningService<RoleClient, McpsClientHandler>,
    last_used: Instant,
}

impl StdioProcess {
    async fn shutdown(self) {
        self.service.cancel().await.ok();
    }
}

type ProcSlot = Arc<Mutex<Option<StdioProcess>>>;
type ProcMap = HashMap<(Uuid, CredOwner), ProcSlot>;
type StderrRing = Arc<Mutex<VecDeque<String>>>;

#[derive(Clone, Default)]
pub struct StdioPool {
    procs: Arc<RwLock<ProcMap>>,
    stderr_logs: Arc<RwLock<HashMap<Uuid, StderrRing>>>,
}

impl StdioPool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spawn_reaper(&self) {
        let pool = self.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(60));
            loop {
                interval.tick().await;
                pool.reap_idle().await;
            }
        });
    }

    async fn reap_idle(&self) {
        let slots: Vec<ProcSlot> = self.procs.read().await.values().cloned().collect();
        for slot in slots {
            let mut guard = slot.lock().await;
            let expired = guard.as_ref().is_some_and(|proc| {
                proc.last_used.elapsed() >= IDLE_TTL || proc.service.is_closed()
            });
            if expired && let Some(proc) = guard.take() {
                proc.shutdown().await;
            }
        }
    }

    pub async fn shutdown_all(&self) {
        let slots: Vec<ProcSlot> = self.procs.write().await.drain().map(|(_, v)| v).collect();
        for slot in slots {
            if let Some(proc) = slot.lock().await.take() {
                proc.shutdown().await;
            }
        }
    }

    pub async fn invalidate_server(&self, server_id: Uuid) {
        let removed: Vec<ProcSlot> = {
            let mut guard = self.procs.write().await;
            let keys: Vec<(Uuid, CredOwner)> = guard
                .keys()
                .copied()
                .filter(|(sid, _)| *sid == server_id)
                .collect();
            keys.into_iter().filter_map(|k| guard.remove(&k)).collect()
        };
        for slot in removed {
            if let Some(proc) = slot.lock().await.take() {
                proc.shutdown().await;
            }
        }
    }

    pub async fn stderr_lines(&self, server_id: Uuid) -> Vec<String> {
        let Some(ring) = self.stderr_logs.read().await.get(&server_id).cloned() else {
            return Vec::new();
        };
        ring.lock().await.iter().cloned().collect()
    }

    pub async fn rpc(
        &self,
        server: &Server,
        owner: CredOwner,
        extra_env: &HashMap<String, String>,
        method: &str,
        params: Value,
    ) -> Result<Value> {
        let slot = self.slot_for((server.id, owner)).await;
        let mut guard = slot.lock().await;
        let timeout =
            Duration::from_millis(u64::try_from(server.timeout_ms.max(1000)).unwrap_or(30_000));

        let needs_spawn = guard.as_ref().is_none_or(|proc| proc.service.is_closed());
        if needs_spawn {
            if let Some(old) = guard.take() {
                old.shutdown().await;
            }
            let spawned = self.spawn_and_init(server, extra_env, timeout).await?;
            *guard = Some(spawned);
        }

        let Some(proc) = guard.as_mut() else {
            return Err(GatewayError::Upstream(
                "failed to initialize stdio process".to_owned(),
            ));
        };

        let peer = proc.service.peer().clone();
        let result = dispatch_peer_rpc(&peer, &server.slug, method, params, timeout).await;
        match result {
            Ok(val) => {
                proc.last_used = Instant::now();
                Ok(val)
            }
            Err(err) => {
                if let Some(old) = guard.take() {
                    old.shutdown().await;
                }
                Err(err)
            }
        }
    }

    async fn slot_for(&self, key: (Uuid, CredOwner)) -> ProcSlot {
        if let Some(existing) = self.procs.read().await.get(&key) {
            return Arc::clone(existing);
        }
        let mut guard = self.procs.write().await;
        Arc::clone(
            guard
                .entry(key)
                .or_insert_with(|| Arc::new(Mutex::new(None))),
        )
    }

    async fn stderr_ring(&self, server_id: Uuid) -> StderrRing {
        if let Some(existing) = self.stderr_logs.read().await.get(&server_id) {
            return Arc::clone(existing);
        }
        let mut guard = self.stderr_logs.write().await;
        Arc::clone(
            guard
                .entry(server_id)
                .or_insert_with(|| Arc::new(Mutex::new(VecDeque::with_capacity(STDERR_CAP)))),
        )
    }

    async fn spawn_and_init(
        &self,
        server: &Server,
        extra_env: &HashMap<String, String>,
        timeout: Duration,
    ) -> Result<StdioProcess> {
        let cmd_str = server
            .command
            .as_deref()
            .filter(|c| !c.trim().is_empty())
            .ok_or_else(|| {
                GatewayError::BadRequest(format!("stdio server '{}' missing command", server.slug))
            })?;

        let args = server.args.clone();
        let cwd = server
            .cwd
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let env_keys = server.env_keys.clone();
        let extra = extra_env.clone();

        let command = CommandWrap::with_new(cmd_str, move |cmd| {
            cmd.args(&args);
            if let Some(dir) = &cwd {
                cmd.current_dir(dir);
            }
            for key in &env_keys {
                if let Ok(val) = std::env::var(key) {
                    cmd.env(key, val);
                }
            }
            for (k, v) in &extra {
                cmd.env(k, v);
            }
        });

        let (transport, stderr_opt) = TokioChildProcess::builder(command)
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| GatewayError::Upstream(format!("failed to spawn '{cmd_str}': {e}")))?;

        if let Some(stderr) = stderr_opt {
            let ring = self.stderr_ring(server.id).await;
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr);
                let mut line = String::new();
                while let Ok(n) = reader.read_line(&mut line).await {
                    if n == 0 {
                        break;
                    }
                    let mut guard = ring.lock().await;
                    if guard.len() >= STDERR_CAP {
                        let _ = guard.pop_front();
                    }
                    guard.push_back(line.trim_end().to_owned());
                    line.clear();
                }
            });
        }

        let service = tokio::time::timeout(
            timeout,
            McpsClientHandler::for_initialize()
                .serve_with_lifecycle(transport, ClientLifecycleMode::Initialize),
        )
        .await
        .map_err(|_| GatewayError::Timeout)?
        .map_err(|e| map_init_error(&server.slug, &e))?;

        Ok(StdioProcess {
            service,
            last_used: Instant::now(),
        })
    }
}
