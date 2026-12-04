use pricing_core::types::{BondTermSheet, MarketSnapshot};
use redis::aio::ConnectionManager;
use redis::{AsyncCommands, RedisError};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

pub const JOB_STREAM: &str = "yubi:jobs:stream";
pub const JOB_GROUP: &str = "yubi:workers";

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("redis error: {0}")]
    Redis(#[from] RedisError),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

/// Async jobs processed by the Redis Streams background worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AsyncJob {
    MarketSync {
        tenant_id: Uuid,
        provider: String,
    },
    BatchPrice {
        job_id: Uuid,
        tenant_id: Uuid,
        bonds: Vec<BondTermSheet>,
    },
}

#[derive(Clone)]
pub struct RedisStore {
    conn: ConnectionManager,
}

impl RedisStore {
    pub async fn connect(redis_url: &str) -> Result<Self, CacheError> {
        let client = redis::Client::open(redis_url)?;
        let conn = ConnectionManager::new(client).await?;
        Ok(Self { conn })
    }

    pub async fn ping(&self) -> Result<(), CacheError> {
        let mut c = self.conn.clone();
        let _: String = redis::cmd("PING").query_async(&mut c).await?;
        Ok(())
    }

    pub async fn get_latest_market(
        &self,
        tenant_id: Uuid,
    ) -> Result<Option<MarketSnapshot>, CacheError> {
        let mut c = self.conn.clone();
        let key = format!("market:latest:{tenant_id}");
        let raw: Option<String> = c.get(key).await?;
        match raw {
            Some(s) => Ok(Some(serde_json::from_str(&s)?)),
            None => Ok(None),
        }
    }

    pub async fn set_latest_market(
        &self,
        tenant_id: Uuid,
        snapshot: &MarketSnapshot,
        ttl_secs: u64,
    ) -> Result<(), CacheError> {
        let mut c = self.conn.clone();
        let key = format!("market:latest:{tenant_id}");
        let payload = serde_json::to_string(snapshot)?;
        let _: () = c.set_ex(key, payload, ttl_secs).await?;
        Ok(())
    }

    /// Enqueues an async job onto Redis Streams (`XADD`).
    pub async fn enqueue_job(&self, job: &AsyncJob) -> Result<String, CacheError> {
        let mut c = self.conn.clone();
        let payload = serde_json::to_string(job)?;
        let msg_id: String = redis::cmd("XADD")
            .arg(JOB_STREAM)
            .arg("*")
            .arg("payload")
            .arg(payload)
            .query_async(&mut c)
            .await?;
        Ok(msg_id)
    }

    /// Ensures the Redis Stream consumer group exists.
    pub async fn ensure_consumer_group(&self) -> Result<(), CacheError> {
        let mut c = self.conn.clone();
        let res: Result<String, RedisError> = redis::cmd("XGROUP")
            .arg("CREATE")
            .arg(JOB_STREAM)
            .arg(JOB_GROUP)
            .arg("0")
            .arg("MKSTREAM")
            .query_async(&mut c)
            .await;
        match res {
            Ok(_) => Ok(()),
            Err(e) if e.to_string().contains("BUSYGROUP") => Ok(()),
            Err(e) => Err(CacheError::Redis(e)),
        }
    }

    /// Pops up to `count` pending jobs from Redis Streams (`XREADGROUP`).
    pub async fn read_jobs(
        &self,
        consumer: &str,
        count: usize,
        block_ms: usize,
    ) -> Result<Vec<(String, AsyncJob)>, CacheError> {
        let mut c = self.conn.clone();
        let reply: redis::Value = redis::cmd("XREADGROUP")
            .arg("GROUP")
            .arg(JOB_GROUP)
            .arg(consumer)
            .arg("COUNT")
            .arg(count)
            .arg("BLOCK")
            .arg(block_ms)
            .arg("STREAMS")
            .arg(JOB_STREAM)
            .arg(">")
            .query_async(&mut c)
            .await?;

        let mut jobs = Vec::new();
        if let redis::Value::Array(streams) = reply {
            for stream in streams {
                if let redis::Value::Array(mut parts) = stream {
                    if parts.len() == 2 {
                        if let redis::Value::Array(entries) = parts.remove(1) {
                            for entry in entries {
                                if let redis::Value::Array(mut kv) = entry {
                                    if kv.len() == 2 {
                                        let id: String = redis::from_redis_value(&kv[0])?;
                                        if let redis::Value::Array(fields) = kv.remove(1) {
                                            for pair in fields.chunks(2) {
                                                if pair.len() == 2 {
                                                    let k: String =
                                                        redis::from_redis_value(&pair[0])?;
                                                    if k == "payload" {
                                                        let raw: String =
                                                            redis::from_redis_value(&pair[1])?;
                                                        if let Ok(job) =
                                                            serde_json::from_str::<AsyncJob>(&raw)
                                                        {
                                                            jobs.push((id.clone(), job));
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(jobs)
    }

    pub async fn ack_job(&self, msg_id: &str) -> Result<(), CacheError> {
        let mut c = self.conn.clone();
        let _: i64 = redis::cmd("XACK")
            .arg(JOB_STREAM)
            .arg(JOB_GROUP)
            .arg(msg_id)
            .query_async(&mut c)
            .await?;
        Ok(())
    }
}
