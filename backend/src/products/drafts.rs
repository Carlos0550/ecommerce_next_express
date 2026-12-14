use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

pub const DRAFT_TTL: Duration = Duration::from_secs(30 * 60);
pub const DRAFTS_PER_USER: usize = 20;

#[derive(Debug, Clone)]
pub struct Draft {
    pub temp_id: String,
    pub user_id: String,
    pub fields: Map<String, Value>,
    pub image_path: PathBuf,
    pub image_mime: String,
    pub created_at: i64,
}

impl Draft {
    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("tempId".into(), json!(self.temp_id));
        map.insert("userId".into(), json!(self.user_id));
        for key in ["title", "price", "stock", "category_id", "sku"] {
            if let Some(value) = self.fields.get(key) {
                map.insert(key.into(), value.clone());
            }
        }
        map.insert("imageMime".into(), json!(self.image_mime));
        map.insert("createdAt".into(), json!(self.created_at));
        for key in ["existingImageUrls", "deletedImageUrls", "productId"] {
            if let Some(value) = self.fields.get(key) {
                map.insert(key.into(), value.clone());
            }
        }
        Value::Object(map)
    }

    pub fn summary(&self) -> Value {
        let mut map = Map::new();
        map.insert("tempId".into(), json!(self.temp_id));
        for key in ["title", "category_id", "sku"] {
            if let Some(value) = self.fields.get(key) {
                map.insert(key.into(), value.clone());
            }
        }
        map.insert("createdAt".into(), json!(self.created_at));
        map.insert(
            "imageUrl".into(),
            json!(format!("/api/products/draft/{}/image", self.temp_id)),
        );
        Value::Object(map)
    }
}

struct Entry {
    draft: Draft,
    saved: Instant,
}

pub struct DraftStore {
    ttl: Duration,
    per_user: usize,
    entries: Mutex<HashMap<String, Entry>>,
}

impl Default for DraftStore {
    fn default() -> Self {
        DraftStore::new(DRAFT_TTL, DRAFTS_PER_USER)
    }
}

impl DraftStore {
    pub fn new(ttl: Duration, per_user: usize) -> Self {
        DraftStore {
            ttl,
            per_user,
            entries: Mutex::new(HashMap::new()),
        }
    }

    fn alive(&self, entry: &Entry, now: Instant) -> bool {
        now.saturating_duration_since(entry.saved) <= self.ttl
    }

    pub fn save(&self, draft: Draft, now: Instant) -> Vec<Draft> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let expired: Vec<String> = entries
            .iter()
            .filter(|(_, entry)| !self.alive(entry, now))
            .map(|(id, _)| id.clone())
            .collect();
        let mut evicted: Vec<Draft> = expired
            .iter()
            .filter_map(|id| entries.remove(id).map(|e| e.draft))
            .collect();
        let user = draft.user_id.clone();
        entries.insert(draft.temp_id.clone(), Entry { draft, saved: now });
        let mut mine: Vec<(i64, Instant, String)> = entries
            .iter()
            .filter(|(_, e)| e.draft.user_id == user)
            .map(|(id, e)| (e.draft.created_at, e.saved, id.clone()))
            .collect();
        mine.sort();
        let extra = mine.len().saturating_sub(self.per_user);
        for (_, _, id) in mine.into_iter().take(extra) {
            if let Some(entry) = entries.remove(&id) {
                evicted.push(entry.draft);
            }
        }
        evicted
    }

    pub fn get(&self, temp_id: &str, now: Instant) -> Option<Draft> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries
            .get(temp_id)
            .filter(|entry| self.alive(entry, now))
            .map(|entry| entry.draft.clone())
    }

    pub fn list(&self, user_id: &str, now: Instant) -> Vec<Draft> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let mut mine: Vec<Draft> = entries
            .values()
            .filter(|e| e.draft.user_id == user_id && self.alive(e, now))
            .map(|e| e.draft.clone())
            .collect();
        mine.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then(b.temp_id.cmp(&a.temp_id))
        });
        mine
    }

    pub fn remove(&self, temp_id: &str) -> Option<Draft> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.remove(temp_id).map(|e| e.draft)
    }
}
