mod queue;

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
    pub(crate) conn: ConnectionManager,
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
}
