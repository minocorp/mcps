use std::{
    collections::{HashMap, VecDeque},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};

use mcps_core::types::{CredOwner, Server};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::{Mutex, RwLock},
};
use uuid::Uuid;

use crate::{GatewayError, Result, upstream::http::extract_rpc_result};

const IDLE_TTL: Duration = Duration::from_mins(15);
const STDERR_CAP: usize = 200;

struct StdioProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    last_used: Instant,
    next_id: u64,
}

impl StdioProcess {
    async fn rpc(
        &mut self,
        server_slug: &str,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let mut line = serde_json::to_string(&req)?;
        line.push('\n');

        let fut =
            async {
                self.stdin.write_all(line.as_bytes()).await.map_err(|e| {
                    GatewayError::Upstream(format!("{server_slug} stdin write: {e}"))
                })?;
                self.stdin.flush().await.map_err(|e| {
                    GatewayError::Upstream(format!("{server_slug} stdin flush: {e}"))
                })?;

                let mut buf = String::new();
                loop {
                    buf.clear();
                    let n = self.stdout.read_line(&mut buf).await.map_err(|e| {
                        GatewayError::Upstream(format!("{server_slug} stdout read: {e}"))
                    })?;
                    if n == 0 {
                        return Err(GatewayError::Upstream(format!(
                            "{server_slug} stdio process exited"
                        )));
                    }
                    let trimmed = buf.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                        continue;
                    };
                    if val.get("id").and_then(Value::as_u64) == Some(id) {
                        self.last_used = Instant::now();
                        return extract_rpc_result(server_slug, &val);
                    }
                }
            };

        tokio::time::timeout(timeout, fut)
            .await
            .map_err(|_| GatewayError::Timeout)?
    }

    async fn shutdown(&mut self) {
        self.child.kill().await.ok();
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
        let slots: Vec<Arc<Mutex<Option<StdioProcess>>>> =
            self.procs.read().await.values().cloned().collect();
        for slot in slots {
            let mut guard = slot.lock().await;
            if let Some(proc) = guard.as_mut()
                && proc.last_used.elapsed() >= IDLE_TTL
            {
                proc.shutdown().await;
                *guard = None;
            }
        }
    }

    pub async fn shutdown_all(&self) {
        let slots: Vec<Arc<Mutex<Option<StdioProcess>>>> =
            self.procs.read().await.values().cloned().collect();
        for slot in slots {
            let mut guard = slot.lock().await;
            if let Some(proc) = guard.as_mut() {
                proc.shutdown().await;
            }
            *guard = None;
        }
    }

    pub async fn invalidate_server(&self, server_id: Uuid) {
        let removed: Vec<Arc<Mutex<Option<StdioProcess>>>> = {
            let mut guard = self.procs.write().await;
            let keys: Vec<(Uuid, CredOwner)> = guard
                .keys()
                .copied()
                .filter(|(sid, _)| *sid == server_id)
                .collect();
            keys.into_iter().filter_map(|k| guard.remove(&k)).collect()
        };
        for slot in removed {
            let mut guard = slot.lock().await;
            if let Some(proc) = guard.as_mut() {
                proc.shutdown().await;
            }
            *guard = None;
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

        if guard.is_none() {
            let spawned = self.spawn_and_init(server, extra_env, timeout).await?;
            *guard = Some(spawned);
        }

        let Some(proc) = guard.as_mut() else {
            return Err(GatewayError::Upstream(
                "failed to initialize stdio process".to_owned(),
            ));
        };

        let result = proc.rpc(&server.slug, method, params, timeout).await;
        if result.is_err() {
            proc.shutdown().await;
            *guard = None;
        }
        result
    }

    async fn slot_for(&self, key: (Uuid, CredOwner)) -> Arc<Mutex<Option<StdioProcess>>> {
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

    async fn stderr_ring(&self, server_id: Uuid) -> Arc<Mutex<VecDeque<String>>> {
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

        let mut cmd = Command::new(cmd_str);
        cmd.args(&server.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(cwd) = &server.cwd
            && !cwd.trim().is_empty()
        {
            cmd.current_dir(cwd);
        }

        for key in &server.env_keys {
            if let Ok(val) = std::env::var(key) {
                cmd.env(key, val);
            }
        }
        for (k, v) in extra_env {
            cmd.env(k, v);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| GatewayError::Upstream(format!("failed to spawn '{cmd_str}': {e}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| GatewayError::Upstream("missing child stdin".to_owned()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| GatewayError::Upstream("missing child stdout".to_owned()))?;

        if let Some(stderr) = child.stderr.take() {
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

        let mut proc = StdioProcess {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            last_used: Instant::now(),
            next_id: 0,
        };

        let _ = proc
            .rpc(
                &server.slug,
                "initialize",
                json!({
                    "protocolVersion": "2025-03-26",
                    "capabilities": {},
                    "clientInfo": {
                        "name": "mcps",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
                timeout,
            )
            .await?;

        let notif = "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n";
        proc.stdin.write_all(notif.as_bytes()).await.ok();
        proc.stdin.flush().await.ok();

        Ok(proc)
    }
}
