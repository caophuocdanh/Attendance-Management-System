use axum::{
    body::Body,
    extract::{ConnectInfo, State},
    http::{HeaderMap, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Duration, Local, Utc};
use shared_types::{
    ApiResponse, BlockedIpDto, LogCategory, LogLevel, RecentIpDto, SecurityIpsResponse,
    SseEventPayload,
};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Instant,
};

use crate::{devices::emit_notification, sse::emit_event, AppState};

#[derive(Debug, Clone)]
struct Bucket {
    tokens: f64,
    last_refill: Instant,
    last_ddos_logged: Option<Instant>,
    ddos_strikes: u32,
    strike_window_start: Instant,
}

#[derive(Debug, Clone)]
struct BlockedEntry {
    reason: String,
    blocked_at: DateTime<Utc>,
    blocked_until: DateTime<Utc>,
}

#[derive(Debug, Clone)]
struct LoginFailEntry {
    count: u32,
    first_fail_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
struct RecentIpEntry {
    request_count: u64,
    last_seen_at: DateTime<Utc>,
    last_path: String,
}

#[derive(Clone)]
pub struct RateLimiter {
    per_second: f64,
    burst: f64,
    pub trust_proxy: bool,
    buckets: Arc<Mutex<HashMap<String, Bucket>>>,
    blocked_ips: Arc<Mutex<HashMap<String, BlockedEntry>>>,
    failed_logins: Arc<Mutex<HashMap<String, LoginFailEntry>>>,
    recent_ips: Arc<Mutex<HashMap<String, RecentIpEntry>>>,
}

impl RateLimiter {
    pub fn new(per_second: u32, burst: u32) -> Self {
        Self {
            per_second: per_second as f64,
            burst: burst as f64,
            trust_proxy: false,
            buckets: Arc::new(Mutex::new(HashMap::new())),
            blocked_ips: Arc::new(Mutex::new(HashMap::new())),
            failed_logins: Arc::new(Mutex::new(HashMap::new())),
            recent_ips: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn with_trust_proxy(mut self, trust_proxy: bool) -> Self {
        self.trust_proxy = trust_proxy;
        self
    }

    pub fn is_ip_blocked(&self, ip: &str) -> Option<BlockedIpDto> {
        let mut map = self.blocked_ips.lock().unwrap_or_else(|e| e.into_inner());
        let now = Utc::now();
        map.retain(|_, v| v.blocked_until > now);
        map.get(ip).map(|v| {
            let rem = (v.blocked_until - now).num_minutes().max(1);
            BlockedIpDto {
                ip: ip.to_string(),
                reason: v.reason.clone(),
                blocked_at: v.blocked_at.to_rfc3339(),
                blocked_until: v.blocked_until.to_rfc3339(),
                remaining_minutes: rem,
            }
        })
    }

    pub fn block_ip(&self, ip: &str, reason: &str, minutes: i64) -> BlockedIpDto {
        let now = Utc::now();
        let mins = minutes.clamp(1, 43_200);
        let until = now + Duration::minutes(mins);
        let entry = BlockedEntry {
            reason: reason.to_string(),
            blocked_at: now,
            blocked_until: until,
        };
        let mut map = self.blocked_ips.lock().unwrap_or_else(|e| e.into_inner());
        map.insert(ip.to_string(), entry);
        BlockedIpDto {
            ip: ip.to_string(),
            reason: reason.to_string(),
            blocked_at: now.to_rfc3339(),
            blocked_until: until.to_rfc3339(),
            remaining_minutes: mins,
        }
    }

    pub fn unblock_ip(&self, ip: &str) -> bool {
        let removed_block = self
            .blocked_ips
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(ip)
            .is_some();
        self.failed_logins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(ip);
        removed_block
    }

    /// Ghi nhận 1 lần đăng nhập thất bại theo IP. Đạt 5 lần -> tự động block 30 phút.
    pub fn record_login_failure(&self, ip: &str) -> (u32, Option<BlockedIpDto>) {
        let now = Utc::now();
        let mut map = self.failed_logins.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, v| (now - v.first_fail_at).num_minutes() < 30);

        let entry = map.entry(ip.to_string()).or_insert(LoginFailEntry {
            count: 0,
            first_fail_at: now,
        });
        if (now - entry.first_fail_at).num_minutes() >= 30 {
            entry.count = 0;
            entry.first_fail_at = now;
        }
        entry.count += 1;
        let cnt = entry.count;
        if cnt >= 5 {
            map.remove(ip);
            let blk = self.block_ip(ip, "Đăng nhập sai quá 5 lần liên tiếp", 30);
            return (cnt, Some(blk));
        }
        (cnt, None)
    }

    pub fn reset_login_failures(&self, ip: &str) {
        self.failed_logins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(ip);
    }

    pub fn record_recent_ip(&self, ip: &str, path: &str) {
        let now = Utc::now();
        let mut map = self.recent_ips.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > 512 {
            map.retain(|_, v| (now - v.last_seen_at).num_minutes() < 60);
        }
        let entry = map.entry(ip.to_string()).or_insert(RecentIpEntry {
            request_count: 0,
            last_seen_at: now,
            last_path: path.to_string(),
        });
        entry.request_count += 1;
        entry.last_seen_at = now;
        entry.last_path = path.to_string();
    }

    pub fn security_snapshot(&self) -> SecurityIpsResponse {
        let now = Utc::now();
        let mut blk_map = self.blocked_ips.lock().unwrap_or_else(|e| e.into_inner());
        blk_map.retain(|_, v| v.blocked_until > now);
        let mut blocked: Vec<BlockedIpDto> = blk_map
            .iter()
            .map(|(ip, v)| BlockedIpDto {
                ip: ip.clone(),
                reason: v.reason.clone(),
                blocked_at: v.blocked_at.to_rfc3339(),
                blocked_until: v.blocked_until.to_rfc3339(),
                remaining_minutes: (v.blocked_until - now).num_minutes().max(1),
            })
            .collect();
        blocked.sort_by(|a, b| b.blocked_at.cmp(&a.blocked_at));

        let rec_map = self.recent_ips.lock().unwrap_or_else(|e| e.into_inner());
        let mut recent: Vec<RecentIpDto> = rec_map
            .iter()
            .map(|(ip, v)| RecentIpDto {
                ip: ip.clone(),
                request_count: v.request_count,
                last_seen_at: v.last_seen_at.to_rfc3339(),
                last_path: v.last_path.clone(),
                is_blocked: blk_map.contains_key(ip),
            })
            .collect();
        recent.sort_by(|a, b| b.last_seen_at.cmp(&a.last_seen_at));
        recent.truncate(100);

        SecurityIpsResponse { blocked, recent }
    }

    /// Kiểm tra và tiêu thụ 1 token. Trả về `(allowed, should_log_ddos)`.
    pub fn check(&self, key: &str) -> (bool, bool) {
        let (allowed, should_log, _) = self.check_with_autoban(key);
        (allowed, should_log)
    }

    /// Trả về `(allowed, should_log_ddos, newly_autobanned)`.
    pub fn check_with_autoban(&self, key: &str) -> (bool, bool, bool) {
        let mut map = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();

        if map.len() > 2048 {
            map.retain(|_, b| now.duration_since(b.last_refill).as_secs() < 300);
        }

        let bucket = map.entry(key.to_string()).or_insert(Bucket {
            tokens: self.burst,
            last_refill: now,
            last_ddos_logged: None,
            ddos_strikes: 0,
            strike_window_start: now,
        });

        let elapsed = now.duration_since(bucket.last_refill).as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * self.per_second).min(self.burst);
        bucket.last_refill = now;

        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            (true, false, false)
        } else {
            if now.duration_since(bucket.strike_window_start).as_secs() > 10 {
                bucket.ddos_strikes = 0;
                bucket.strike_window_start = now;
            }
            bucket.ddos_strikes += 1;
            let newly_banned = if bucket.ddos_strikes >= 5 {
                bucket.ddos_strikes = 0;
                self.block_ip(key, "Tự động chặn DDoS (vượt ngưỡng tần suất)", 30);
                true
            } else {
                false
            };

            let should_log = match bucket.last_ddos_logged {
                Some(last) => now.duration_since(last).as_secs() >= 5,
                None => true,
            };
            if should_log || newly_banned {
                bucket.last_ddos_logged = Some(now);
            }
            (false, should_log || newly_banned, newly_banned)
        }
    }
}

pub fn extract_ip_from_parts(
    headers: &HeaderMap,
    connect_info: Option<&SocketAddr>,
    trust_proxy: bool,
) -> String {
    if trust_proxy {
        if let Some(forwarded) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
            if let Some(first) = forwarded.split(',').next() {
                let ip = first.trim();
                if !ip.is_empty() {
                    return ip.to_string();
                }
            }
        }
        if let Some(cf_ip) = headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()) {
            let ip = cf_ip.trim();
            if !ip.is_empty() {
                return ip.to_string();
            }
        }
    }
    if let Some(addr) = connect_info {
        return addr.ip().to_string();
    }
    "127.0.0.1".to_string()
}

pub fn extract_client_ip(req: &Request<Body>, trust_proxy: bool) -> String {
    let conn = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0);
    extract_ip_from_parts(req.headers(), conn.as_ref(), trust_proxy)
}

pub async fn rate_limit_middleware(
    State(state): State<Arc<AppState>>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let ip = extract_client_ip(&req, state.rate_limiter.trust_proxy);
    let path = req.uri().path().to_string();
    state.rate_limiter.record_recent_ip(&ip, &path);

    if let Some(blocked) = state.rate_limiter.is_ip_blocked(&ip) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(ApiResponse::err(
                "IP_BLOCKED",
                format!(
                    "IP {} đang bị tạm khóa ({}, còn {} phút)",
                    ip, blocked.reason, blocked.remaining_minutes
                ),
                None,
            )),
        )
            .into_response();
    }

    let (allowed, should_log, newly_banned) = state.rate_limiter.check_with_autoban(&ip);

    if !allowed {
        if should_log {
            let msg = if newly_banned {
                format!("Đã TỰ ĐỘNG CHẶN IP {} trong 30 phút do DDoS tại {}", ip, path)
            } else {
                format!("Phát hiện lưu lượng bất thường / nghi ngờ DDoS từ IP {} tại {}", ip, path)
            };
            let _ = state
                .db
                .insert_system_log(
                    LogCategory::Ddos,
                    if newly_banned { LogLevel::Error } else { LogLevel::Warn },
                    None,
                    Some(&ip),
                    None,
                    &msg,
                    Some(serde_json::json!({ "path": path, "ip": ip, "blocked": newly_banned })),
                )
                .await;
            emit_event(
                &state,
                SseEventPayload::ErrorLog {
                    time: Local::now().format("%H:%M:%S").to_string(),
                    category: LogCategory::Ddos,
                    message: msg.clone(),
                },
            );
            if newly_banned {
                emit_notification(&state, "Tự động chặn IP DDoS", &msg, LogLevel::Error, "security").await;
            }
        }
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(ApiResponse::err(
                "RATE_LIMITED",
                "Quá nhiều yêu cầu từ địa chỉ IP của bạn, vui lòng thử lại sau",
                None,
            )),
        )
            .into_response();
    }

    next.run(req).await
}
