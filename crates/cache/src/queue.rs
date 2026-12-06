use redis::RedisError;

use crate::{AsyncJob, CacheError, RedisStore, JOB_GROUP, JOB_STREAM};

impl RedisStore {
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
        parse_stream_reply(reply)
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

fn parse_stream_reply(reply: redis::Value) -> Result<Vec<(String, AsyncJob)>, CacheError> {
    let mut jobs = Vec::new();
    let redis::Value::Array(streams) = reply else { return Ok(jobs) };
    for stream in streams {
        let redis::Value::Array(mut parts) = stream else { continue };
        if parts.len() != 2 { continue; }
        let redis::Value::Array(entries) = parts.remove(1) else { continue };
        for entry in entries {
            let redis::Value::Array(mut kv) = entry else { continue };
            if kv.len() != 2 { continue; }
            let id: String = redis::from_redis_value(&kv[0])?;
            let redis::Value::Array(fields) = kv.remove(1) else { continue };
            for pair in fields.chunks(2) {
                if pair.len() == 2 && redis::from_redis_value::<String>(&pair[0])? == "payload" {
                    let raw: String = redis::from_redis_value(&pair[1])?;
                    if let Ok(job) = serde_json::from_str::<AsyncJob>(&raw) {
                        jobs.push((id.clone(), job));
                    }
                }
            }
        }
    }
    Ok(jobs)
}
