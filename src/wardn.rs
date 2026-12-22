//! Wardn client for the org identity (#227): `GET /v1/me` and `GET /v1/members`,
//! cached in memory and in `wardn-cache.json` so the last known values survive
//! Wardn being down. #226 adds the org token refresh to the same loop.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::RwLock;

/// Keychain service for the member's `wd_` key. The account is the Wardn URL,
/// so a changed `wardn_url` never sends a key to another server.
pub const KEY_SERVICE: &str = "mynd-wardn";

pub fn load_key(url: &str) -> Option<String> {
    let entry = match crate::secure_store::entry(KEY_SERVICE, url) {
        Ok(entry) => entry,
        Err(e) => {
            tracing::warn!("could not open the keychain for the Wardn key ({e})");
            return None;
        }
    };
    match entry.get_password() {
        Ok(key) => Some(key),
        Err(crate::secure_store::Error::NoEntry) => None,
        Err(e) => {
            tracing::warn!("could not read the Wardn key for {url} from the keychain ({e})");
            None
        }
    }
}

/// [`load_key`] on a blocking thread, given up after 10 s, so a locked
/// keychain's unlock prompt or a dead Secret Service can't hold up server
/// startup (the same bound the Matrix and Discord daemons use).
pub async fn load_key_bounded(url: &str) -> Option<String> {
    let url = url.to_string();
    read_within(Duration::from_secs(10), move || load_key(&url)).await
}

async fn read_within(
    limit: Duration,
    read: impl FnOnce() -> Option<String> + Send + 'static,
) -> Option<String> {
    match tokio::time::timeout(limit, tokio::task::spawn_blocking(read)).await {
        Ok(Ok(key)) => key,
        Ok(Err(e)) => {
            tracing::warn!("reading the Wardn key from the keychain failed ({e})");
            None
        }
        Err(_) => {
            tracing::warn!(
                "timed out reading the Wardn key from the keychain after {}s; is it locked?",
                limit.as_secs()
            );
            None
        }
    }
}

pub fn cache_path() -> PathBuf {
    crate::db::xdg_data_dir().join("wardn-cache.json")
}

/// Wardn's role names as the dashboard spells them (MYND-015).
pub fn dashboard_role(role: &str) -> &str {
    match role {
        "member" => "writer",
        "read_only" => "reader",
        other => other,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Me {
    pub org: OrgRef,
    pub member: MemberRef,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrgRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MemberRef {
    pub id: String,
    pub email: String,
    pub role: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub id: String,
    pub email: String,
    pub role: String,
    pub joined_at: i64,
}

/// What `wardn-cache.json` holds: Wardn's answers as given (roles unmapped).
#[derive(Clone, Default, Serialize, Deserialize)]
struct Cache {
    url: String,
    me: Option<Me>,
    members: Option<Vec<Member>>,
    members_as_of: Option<i64>,
    last_contact_at: Option<i64>,
}

struct State {
    cache: Cache,
    /// `None` until this run's first attempt finishes.
    connected: Option<bool>,
}

/// No `Debug`: it holds the member's key.
pub struct Wardn {
    url: String,
    key: Option<String>,
    http: reqwest::Client,
    cache_path: PathBuf,
    state: RwLock<State>,
    /// One refresh at a time: the loop and the members endpoint would
    /// otherwise share the cache's tmp file, and a slow failure could land
    /// after a newer success.
    refreshing: tokio::sync::Mutex<()>,
}

pub type SharedWardn = Arc<Wardn>;

impl Wardn {
    pub fn new(url: String, key: Option<String>, cache_path: PathBuf) -> SharedWardn {
        let cache = std::fs::read(&cache_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Cache>(&bytes).ok())
            .filter(|cache| cache.url == url)
            .unwrap_or_else(|| Cache {
                url: url.clone(),
                ..Cache::default()
            });
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("build the Wardn HTTP client");
        Arc::new(Wardn {
            url,
            key,
            http,
            cache_path,
            state: RwLock::new(State {
                cache,
                connected: None,
            }),
            refreshing: tokio::sync::Mutex::new(()),
        })
    }

    /// Asks Wardn for `/v1/me`, then `/v1/members`. True when `/v1/me` answered.
    pub async fn refresh(&self) -> bool {
        let _one_at_a_time = self.refreshing.lock().await;
        let Some(key) = &self.key else {
            tracing::warn!(
                "no Wardn key in the keychain for {}; org identity unavailable",
                self.url
            );
            self.state.write().await.connected = Some(false);
            return false;
        };
        let me: Me = match self.get(key, "/v1/me").await {
            Ok(me) => me,
            Err(e) => {
                tracing::warn!("Wardn at {} did not answer /v1/me ({e:#})", self.url);
                self.state.write().await.connected = Some(false);
                return false;
            }
        };
        let members = self.get::<Vec<Member>>(key, "/v1/members").await;
        let now = chrono::Utc::now().timestamp();
        let cache = {
            let mut state = self.state.write().await;
            state.connected = Some(true);
            state.cache.me = Some(me);
            state.cache.last_contact_at = Some(now);
            match members {
                Ok(members) => {
                    state.cache.members = Some(members);
                    state.cache.members_as_of = Some(now);
                }
                Err(e) => {
                    tracing::warn!("Wardn at {} did not answer /v1/members ({e:#})", self.url)
                }
            }
            state.cache.clone()
        };
        if let Err(e) = write_cache(&self.cache_path, &cache) {
            tracing::warn!("could not write {} ({e:#})", self.cache_path.display());
        }
        true
    }

    async fn get<T: DeserializeOwned>(&self, key: &str, path: &str) -> anyhow::Result<T> {
        let res = self
            .http
            .get(format!("{}{path}", self.url))
            .bearer_auth(key)
            .send()
            .await?;
        let status = res.status();
        anyhow::ensure!(status.is_success(), "HTTP {status}");
        Ok(res.json().await?)
    }

    /// `/status` `org` additions: identity when known, and always `wardn`.
    pub async fn status_fields(&self) -> Map<String, Value> {
        let state = self.state.read().await;
        let mut fields = Map::new();
        if let Some(me) = &state.cache.me {
            fields.insert("id".into(), json!(me.org.id));
            fields.insert("name".into(), json!(me.org.name));
            fields.insert("account".into(), json!(me.member.email));
            fields.insert("role".into(), json!(dashboard_role(&me.member.role)));
        }
        fields.insert(
            "wardn".into(),
            json!({
                "connected": state.connected,
                "url": self.url,
                "last_contact_at": state.cache.last_contact_at,
            }),
        );
        fields
    }

    /// The last member list Wardn gave, with dashboard roles, and when it came.
    pub async fn members(&self) -> Option<(Vec<Member>, i64)> {
        let state = self.state.read().await;
        let members = state
            .cache
            .members
            .as_ref()?
            .iter()
            .map(|m| Member {
                role: dashboard_role(&m.role).to_string(),
                ..m.clone()
            })
            .collect();
        Some((members, state.cache.members_as_of?))
    }
}

fn write_cache(path: &Path, cache: &Cache) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(cache)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub async fn run_refresh_loop(wardn: SharedWardn, interval_seconds: u64) {
    loop {
        wardn.refresh().await;
        tokio::time::sleep(Duration::from_secs(interval_seconds.max(30))).await;
    }
}

#[cfg(test)]
pub(crate) mod fake {
    //! A stand-in Wardn on 127.0.0.1 that answers `/v1/me` and `/v1/members`
    //! with whatever the test sets, and records every `Authorization` header.

    use axum::{
        Router,
        extract::State,
        http::{HeaderMap, StatusCode},
        routing::get,
    };
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    pub(crate) const KEY: &str = "wd_secretkey123";
    pub(crate) const ME: &str = r#"{"org":{"id":"org_1","name":"Northwind Labs"},"member":{"id":"m_1","email":"a@n.dev","role":"member"}}"#;
    pub(crate) const MEMBERS: &str = r#"[{"id":"m_1","email":"a@n.dev","role":"member","joined_at":1797000000},{"id":"m_2","email":"mira@n.dev","role":"admin","joined_at":1796000000},{"id":"m_3","email":"lee@n.dev","role":"read_only","joined_at":1796500000}]"#;

    type Answer = Arc<Mutex<(u16, &'static str)>>;

    #[derive(Clone)]
    struct Shared {
        me: Answer,
        members: Answer,
        auth: Arc<Mutex<Vec<String>>>,
        me_delay: Arc<Mutex<Duration>>,
    }

    impl Shared {
        fn reply(&self, answer: &Answer, headers: &HeaderMap) -> (StatusCode, &'static str) {
            let auth = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default();
            self.auth.lock().unwrap().push(auth.to_string());
            let (status, body) = *answer.lock().unwrap();
            (StatusCode::from_u16(status).unwrap(), body)
        }
    }

    pub(crate) struct FakeWardn {
        pub url: String,
        shared: Shared,
    }

    impl FakeWardn {
        pub(crate) async fn start() -> Self {
            let shared = Shared {
                me: Arc::new(Mutex::new((200, ME))),
                members: Arc::new(Mutex::new((200, MEMBERS))),
                auth: Arc::default(),
                me_delay: Arc::default(),
            };
            let app =
                Router::new()
                    .route(
                        "/v1/me",
                        get(|State(s): State<Shared>, h: HeaderMap| async move {
                            // The answer is fixed when the request arrives; the delay comes after.
                            let delay = *s.me_delay.lock().unwrap();
                            let answer = s.reply(&s.me, &h);
                            tokio::time::sleep(delay).await;
                            answer
                        }),
                    )
                    .route(
                        "/v1/members",
                        get(|State(s): State<Shared>, h: HeaderMap| async move {
                            s.reply(&s.members, &h)
                        }),
                    )
                    .with_state(shared.clone());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            FakeWardn { url, shared }
        }

        pub(crate) fn answer_me(&self, status: u16, body: &'static str) {
            *self.shared.me.lock().unwrap() = (status, body);
        }

        /// Delays every later `/v1/me` answer by `delay`.
        pub(crate) fn delay_me(&self, delay: Duration) {
            *self.shared.me_delay.lock().unwrap() = delay;
        }

        pub(crate) fn answer_members(&self, status: u16, body: &'static str) {
            *self.shared.members.lock().unwrap() = (status, body);
        }

        /// Every request's `Authorization` value, in order ("" when absent).
        pub(crate) fn auth_headers(&self) -> Vec<String> {
            self.shared.auth.lock().unwrap().clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{FakeWardn, KEY};
    use super::*;
    use serde_json::json;

    fn w(dir: &tempfile::TempDir, url: &str, key: Option<&str>) -> SharedWardn {
        Wardn::new(
            url.to_string(),
            key.map(String::from),
            dir.path().join("wardn-cache.json"),
        )
    }

    async fn fields(w: &Wardn) -> Value {
        Value::Object(w.status_fields().await)
    }

    fn recent(t: i64) -> bool {
        (chrono::Utc::now().timestamp() - t).abs() <= 5
    }

    #[tokio::test]
    async fn key_read_gives_up_after_the_limit() {
        let start = std::time::Instant::now();
        let key = read_within(Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_secs(1));
            Some("late".to_string())
        })
        .await;
        assert_eq!(key, None);
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    #[tokio::test]
    async fn key_read_returns_the_key_in_time() {
        let key = read_within(Duration::from_secs(5), || Some(KEY.to_string())).await;
        assert_eq!(key.as_deref(), Some(KEY));
    }

    #[test]
    fn dashboard_role_maps_wardn_roles() {
        assert_eq!(dashboard_role("admin"), "admin");
        assert_eq!(dashboard_role("member"), "writer");
        assert_eq!(dashboard_role("read_only"), "reader");
        assert_eq!(dashboard_role("owner"), "owner");
    }

    #[tokio::test]
    async fn refresh_sends_the_key_and_fills_status_fields() {
        let fake = FakeWardn::start().await;
        let dir = tempfile::tempdir().unwrap();
        let wardn = w(&dir, &fake.url, Some(KEY));
        assert!(wardn.refresh().await);
        assert_eq!(fake.auth_headers(), vec![format!("Bearer {KEY}"); 2]);
        let f = fields(&wardn).await;
        assert_eq!(f["id"], "org_1");
        assert_eq!(f["name"], "Northwind Labs");
        assert_eq!(f["account"], "a@n.dev");
        assert_eq!(f["role"], "writer");
        assert_eq!(f["wardn"]["connected"], true);
        assert_eq!(f["wardn"]["url"], fake.url.as_str());
        assert!(recent(f["wardn"]["last_contact_at"].as_i64().unwrap()));
    }

    #[tokio::test]
    async fn members_have_dashboard_roles_and_as_of() {
        let fake = FakeWardn::start().await;
        let dir = tempfile::tempdir().unwrap();
        let wardn = w(&dir, &fake.url, Some(KEY));
        assert!(wardn.refresh().await);
        let (members, as_of) = wardn.members().await.unwrap();
        let roles: Vec<_> = members.iter().map(|m| m.role.as_str()).collect();
        assert_eq!(roles, ["writer", "admin", "reader"]);
        assert_eq!(members[1].email, "mira@n.dev");
        assert_eq!(members[0].joined_at, 1797000000);
        assert!(recent(as_of));
    }

    #[tokio::test]
    async fn before_first_refresh_connected_is_null() {
        let dir = tempfile::tempdir().unwrap();
        let wardn = w(&dir, "http://127.0.0.1:9", Some(KEY));
        assert_eq!(
            fields(&wardn).await,
            json!({"wardn": {"connected": null, "url": "http://127.0.0.1:9", "last_contact_at": null}})
        );
    }

    #[tokio::test]
    async fn refresh_failure_keeps_last_values() {
        let fake = FakeWardn::start().await;
        let dir = tempfile::tempdir().unwrap();
        let wardn = w(&dir, &fake.url, Some(KEY));
        assert!(wardn.refresh().await);
        let t = fields(&wardn).await["wardn"]["last_contact_at"].clone();
        fake.answer_me(503, "down");
        assert!(!wardn.refresh().await);
        let f = fields(&wardn).await;
        assert_eq!(f["name"], "Northwind Labs");
        assert_eq!(f["role"], "writer");
        assert_eq!(f["wardn"]["connected"], false);
        assert_eq!(f["wardn"]["last_contact_at"], t);
    }

    #[tokio::test]
    async fn refresh_rejects_non_wardn_answers() {
        for (status, body) in [
            (200, "<html>hi</html>"),
            (404, "not found"),
            (401, "unauthorized"),
        ] {
            let fake = FakeWardn::start().await;
            fake.answer_me(status, body);
            let dir = tempfile::tempdir().unwrap();
            let wardn = w(&dir, &fake.url, Some(KEY));
            assert!(!wardn.refresh().await, "{status} {body}");
            let f = fields(&wardn).await;
            assert_eq!(f["wardn"]["connected"], false, "{status} {body}");
            assert!(f.get("name").is_none(), "{status} {body}");
            assert!(wardn.members().await.is_none(), "{status} {body}");
            assert!(!dir.path().join("wardn-cache.json").exists());
        }
    }

    #[tokio::test]
    async fn members_failure_keeps_identity() {
        let fake = FakeWardn::start().await;
        fake.answer_members(500, "boom");
        let dir = tempfile::tempdir().unwrap();
        let wardn = w(&dir, &fake.url, Some(KEY));
        assert!(wardn.refresh().await);
        let f = fields(&wardn).await;
        assert_eq!(f["wardn"]["connected"], true);
        assert_eq!(f["name"], "Northwind Labs");
        assert!(wardn.members().await.is_none());
    }

    #[tokio::test]
    async fn refresh_without_key_reports_disconnected() {
        let fake = FakeWardn::start().await;
        let dir = tempfile::tempdir().unwrap();
        let wardn = w(&dir, &fake.url, None);
        assert!(!wardn.refresh().await);
        assert!(fake.auth_headers().is_empty());
        let f = fields(&wardn).await;
        assert_eq!(f["wardn"]["connected"], false);
        assert_eq!(f["wardn"]["url"], fake.url.as_str());
    }

    #[tokio::test]
    async fn cache_survives_restart_for_same_url() {
        let fake = FakeWardn::start().await;
        let dir = tempfile::tempdir().unwrap();
        let first = w(&dir, &fake.url, Some(KEY));
        assert!(first.refresh().await);
        let before = fields(&first).await;
        let (_, as_of) = first.members().await.unwrap();

        let second = w(&dir, &fake.url, Some(KEY));
        let f = fields(&second).await;
        assert_eq!(f["name"], "Northwind Labs");
        assert_eq!(f["role"], "writer");
        assert_eq!(f["wardn"]["connected"], Value::Null);
        assert_eq!(
            f["wardn"]["last_contact_at"],
            before["wardn"]["last_contact_at"]
        );
        let (members, cached_as_of) = second.members().await.unwrap();
        assert_eq!(members.len(), 3);
        assert_eq!(cached_as_of, as_of);
    }

    #[tokio::test]
    async fn cache_for_other_url_or_corrupt_is_ignored() {
        let fake = FakeWardn::start().await;
        let dir = tempfile::tempdir().unwrap();
        assert!(w(&dir, &fake.url, Some(KEY)).refresh().await);

        let other = w(&dir, "http://127.0.0.1:9", Some(KEY));
        assert!(fields(&other).await.get("name").is_none());
        assert!(other.members().await.is_none());

        std::fs::write(dir.path().join("wardn-cache.json"), "{not json").unwrap();
        let corrupt = w(&dir, &fake.url, Some(KEY));
        assert!(fields(&corrupt).await.get("name").is_none());
        assert!(corrupt.members().await.is_none());
    }

    #[tokio::test]
    async fn a_slow_failure_never_overwrites_a_newer_success() {
        let fake = FakeWardn::start().await;
        let dir = tempfile::tempdir().unwrap();
        let wardn = w(&dir, &fake.url, Some(KEY));
        fake.answer_me(503, "down");
        fake.delay_me(Duration::from_millis(800));
        let slow = {
            let wardn = wardn.clone();
            tokio::spawn(async move { wardn.refresh().await })
        };
        tokio::time::sleep(Duration::from_millis(200)).await;
        fake.delay_me(Duration::ZERO);
        fake.answer_me(200, super::fake::ME);
        assert!(wardn.refresh().await);
        assert!(!slow.await.unwrap());
        assert_eq!(fields(&wardn).await["wardn"]["connected"], true);
    }

    #[tokio::test]
    async fn key_never_written_to_cache() {
        let fake = FakeWardn::start().await;
        let dir = tempfile::tempdir().unwrap();
        assert!(w(&dir, &fake.url, Some(KEY)).refresh().await);
        let cache = std::fs::read_to_string(dir.path().join("wardn-cache.json")).unwrap();
        assert!(!cache.contains(KEY));
    }
}
