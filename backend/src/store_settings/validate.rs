use std::collections::HashSet;

use rust_decimal::Decimal;
use serde_json::{Map, Value, json};

use super::Delivery;
use crate::sales::money;
use crate::text::js_trim;

const PALETTES: [&str; 3] = ["rosa", "bordo", "dorado"];
const SECTION_TYPES: [&str; 6] = [
    "text",
    "image_text",
    "benefits",
    "image_grid",
    "products",
    "categories",
];
const ICONS: [&str; 8] = [
    "store", "truck", "globe", "heart", "shield", "gift", "card", "star",
];
const SCENES: [&str; 12] = [
    "banner",
    "trazo",
    "crema",
    "labial-grande",
    "gloss-grande",
    "base-grande",
    "paleta-grande",
    "rubor-grande",
    "set-grande",
    "brocha-grande",
    "espejo-grande",
    "serum-grande",
];
const MODES: [&str; 3] = ["best_sellers", "newest", "manual"];

const MAX_SECTIONS: usize = 20;
const MAX_DELIVERIES: usize = 10;
const MAX_TITLE: usize = 80;
const MAX_BODY: usize = 600;
const MAX_DETAIL: usize = 120;
const MAX_LABEL: usize = 40;
const MAX_EYEBROW: usize = 80;
const MAX_LINK: usize = 240;
const MAX_ANNOUNCEMENT: usize = 140;
const MAX_DELIVERY_NAME: usize = 60;
const MAX_MANUAL_PRODUCTS: usize = 8;
const MAX_ID: usize = 64;

pub struct Validated {
    pub config: Value,
    pub deliveries: Vec<Delivery>,
}

pub fn run(raw: Option<&Value>, existing: &HashSet<String>) -> Result<Validated, Vec<Value>> {
    let mut check = Check {
        issues: Vec::new(),
        existing,
        section_ids: HashSet::new(),
        delivery_ids: HashSet::new(),
    };
    let validated = check.store(raw);
    if check.issues.is_empty() {
        Ok(validated)
    } else {
        Err(check.issues)
    }
}

struct Check<'a> {
    issues: Vec<Value>,
    existing: &'a HashSet<String>,
    section_ids: HashSet<String>,
    delivery_ids: HashSet<String>,
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

pub fn valid_link(link: &str) -> bool {
    if link.chars().any(char::is_control) {
        return false;
    }
    if link.starts_with('/') {
        return !link.starts_with("//") && !link.starts_with("/\\");
    }
    let lower = link.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

fn valid_image(image: &str) -> bool {
    match image.strip_prefix("scene:") {
        Some(scene) => SCENES.contains(&scene),
        None => valid_photo(image),
    }
}

fn valid_photo(image: &str) -> bool {
    let lower = image.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && !image.chars().any(|c| c.is_control() || c.is_whitespace())
}

impl Check<'_> {
    fn issue(&mut self, path: &str, message: &str) {
        self.issues
            .push(json!({ "path": path, "message": message }));
    }

    fn text(&mut self, map: &Map<String, Value>, path: &str, key: &str, max: usize) -> String {
        let at = join(path, key);
        let text = match map.get(key) {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(text)) => js_trim(text).to_string(),
            Some(_) => {
                self.issue(&at, "Tiene que ser un texto");
                return String::new();
            }
        };
        if utf16_len(&text) > max {
            self.issue(&at, &format!("Máximo {max} caracteres"));
        }
        text
    }

    fn required(&mut self, map: &Map<String, Value>, path: &str, key: &str, max: usize) -> String {
        let text = self.text(map, path, key, max);
        if text.is_empty() && !matches!(map.get(key), Some(v) if !v.is_string() && !v.is_null()) {
            self.issue(&join(path, key), "Es obligatorio");
        }
        text
    }

    fn link(&mut self, map: &Map<String, Value>, path: &str, key: &str) -> String {
        let text = self.text(map, path, key, MAX_LINK);
        if !text.is_empty() && utf16_len(&text) <= MAX_LINK && !valid_link(&text) {
            self.issue(&join(path, key), "Enlace inválido");
        }
        text
    }

    fn image(&mut self, map: &Map<String, Value>, path: &str, key: &str) -> String {
        let text = self.required(map, path, key, usize::MAX);
        if !text.is_empty() && !valid_image(&text) {
            self.issue(&join(path, key), "Imagen inválida");
        }
        text
    }

    fn optional_photo(&mut self, map: &Map<String, Value>, path: &str, key: &str) -> String {
        let text = self.text(map, path, key, usize::MAX);
        if !text.is_empty() && !valid_photo(&text) {
            self.issue(&join(path, key), "Imagen inválida");
        }
        text
    }

    fn button(&mut self, path: &str, label: &str, href: &str, href_key: &str) {
        if !label.is_empty() && href.is_empty() {
            self.issue(&join(path, href_key), "Falta el enlace del botón");
        }
    }

    fn flag(
        &mut self,
        map: &Map<String, Value>,
        path: &str,
        key: &str,
        default: Option<bool>,
    ) -> bool {
        match map.get(key) {
            Some(Value::Bool(flag)) => *flag,
            None | Some(Value::Null) if default.is_some() => default.unwrap_or(false),
            None | Some(Value::Null) => {
                self.issue(&join(path, key), "Es obligatorio");
                false
            }
            Some(_) => {
                self.issue(&join(path, key), "Tiene que ser verdadero o falso");
                default.unwrap_or(false)
            }
        }
    }

    fn choice(
        &mut self,
        map: &Map<String, Value>,
        path: &str,
        key: &str,
        allowed: &[&str],
    ) -> String {
        match map.get(key) {
            Some(Value::String(text)) if allowed.contains(&text.as_str()) => text.clone(),
            None | Some(Value::Null) => {
                self.issue(&join(path, key), "Es obligatorio");
                String::new()
            }
            Some(_) => {
                self.issue(&join(path, key), "Valor no permitido");
                String::new()
            }
        }
    }

    fn object<'v>(
        &mut self,
        value: Option<&'v Value>,
        path: &str,
    ) -> Option<&'v Map<String, Value>> {
        match value {
            Some(Value::Object(map)) => Some(map),
            None | Some(Value::Null) => {
                self.issue(path, "Es obligatorio");
                None
            }
            Some(_) => {
                self.issue(path, "Tiene que ser un objeto");
                None
            }
        }
    }

    fn list<'v>(&mut self, value: Option<&'v Value>, path: &str) -> Option<&'v Vec<Value>> {
        match value {
            Some(Value::Array(items)) => Some(items),
            None | Some(Value::Null) => {
                self.issue(path, "Es obligatorio");
                None
            }
            Some(_) => {
                self.issue(path, "Tiene que ser una lista");
                None
            }
        }
    }

    fn store(&mut self, raw: Option<&Value>) -> Validated {
        let mut config = Map::new();
        let mut deliveries = Vec::new();
        if let Some(store) = self.object(raw, "store") {
            let visible = self.flag(store, "", "visible", None);
            let palette = self.choice(store, "", "palette", &PALETTES);
            let announcement = self.announcement(store.get("announcement"));
            let banner = self.banner(store.get("banner"));
            let sections = self.sections(store.get("sections"));
            deliveries = self.deliveries(store.get("delivery_options"));
            config.insert("visible".into(), json!(visible));
            config.insert("palette".into(), json!(palette));
            config.insert("announcement".into(), announcement);
            config.insert("banner".into(), banner);
            config.insert("sections".into(), sections);
        }
        Validated {
            config: Value::Object(config),
            deliveries,
        }
    }

    fn announcement(&mut self, value: Option<&Value>) -> Value {
        let path = "announcement";
        let Some(map) = self.object(value, path) else {
            return Value::Null;
        };
        let enabled = self.flag(map, path, "enabled", None);
        let text = self.text(map, path, "text", MAX_ANNOUNCEMENT);
        if enabled && text.is_empty() {
            self.issue(&join(path, "text"), "Es obligatorio");
        }
        let link = self.link(map, path, "link");
        json!({
            "enabled": enabled,
            "text": text,
            "link": if link.is_empty() { Value::Null } else { Value::String(link) },
        })
    }

    fn banner(&mut self, value: Option<&Value>) -> Value {
        let path = "banner";
        let Some(map) = self.object(value, path) else {
            return Value::Null;
        };
        let enabled = self.flag(map, path, "enabled", Some(true));
        let eyebrow = self.text(map, path, "eyebrow", MAX_EYEBROW);
        let title_main = if enabled {
            self.required(map, path, "title_main", MAX_TITLE)
        } else {
            self.text(map, path, "title_main", MAX_TITLE)
        };
        let title_accent = self.text(map, path, "title_accent", MAX_TITLE);
        let subtitle = self.text(map, path, "subtitle", MAX_BODY);
        let cta_label = self.text(map, path, "cta_label", MAX_LABEL);
        let cta_href = self.link(map, path, "cta_href");
        self.button(path, &cta_label, &cta_href, "cta_href");
        let image = self.optional_photo(map, path, "image");
        json!({
            "enabled": enabled,
            "eyebrow": eyebrow,
            "title_main": title_main,
            "title_accent": title_accent,
            "subtitle": subtitle,
            "cta_label": cta_label,
            "cta_href": cta_href,
            "image": image,
        })
    }

    fn sections(&mut self, value: Option<&Value>) -> Value {
        let Some(items) = self.list(value, "sections") else {
            return Value::Array(Vec::new());
        };
        if items.len() > MAX_SECTIONS {
            self.issue("sections", &format!("Máximo {MAX_SECTIONS} secciones"));
        }
        let sections = items
            .iter()
            .enumerate()
            .map(|(index, item)| self.section(item, &format!("sections.{index}")))
            .collect();
        Value::Array(sections)
    }

    fn section(&mut self, value: &Value, path: &str) -> Value {
        let Some(map) = self.object(Some(value), path) else {
            return Value::Null;
        };
        let id = self.fresh_id(map.get("id"), false);
        let kind = self.choice(map, path, "type", &SECTION_TYPES);
        let hidden = self.flag(map, path, "hidden", Some(false));
        let data_path = join(path, "data");
        let data = match self.object(map.get("data"), &data_path) {
            Some(data) => match kind.as_str() {
                "text" => self.text_section(data, &data_path),
                "image_text" => self.image_text_section(data, &data_path),
                "benefits" => self.benefits_section(data, &data_path),
                "image_grid" => self.image_grid_section(data, &data_path),
                "products" => self.products_section(data, &data_path),
                "categories" => self.categories_section(data, &data_path),
                _ => Value::Null,
            },
            None => Value::Null,
        };
        json!({ "id": id, "type": kind, "hidden": hidden, "data": data })
    }

    fn fresh_id(&mut self, raw: Option<&Value>, delivery: bool) -> String {
        let candidate = match raw {
            Some(Value::String(text)) => js_trim(text).to_string(),
            _ => String::new(),
        };
        let keep = !candidate.is_empty()
            && utf16_len(&candidate) <= MAX_ID
            && if delivery {
                self.existing.contains(&candidate) && !self.delivery_ids.contains(&candidate)
            } else {
                !self.section_ids.contains(&candidate)
            };
        let id = if keep { candidate } else { cuid::cuid1() };
        if delivery {
            self.delivery_ids.insert(id.clone());
        } else {
            self.section_ids.insert(id.clone());
        }
        id
    }

    fn text_section(&mut self, data: &Map<String, Value>, path: &str) -> Value {
        let title = self.required(data, path, "title", MAX_TITLE);
        let body = self.text(data, path, "body", MAX_BODY);
        let cta_label = self.text(data, path, "cta_label", MAX_LABEL);
        let cta_href = self.link(data, path, "cta_href");
        self.button(path, &cta_label, &cta_href, "cta_href");
        json!({ "title": title, "body": body, "cta_label": cta_label, "cta_href": cta_href })
    }

    fn image_text_section(&mut self, data: &Map<String, Value>, path: &str) -> Value {
        let panels_path = join(path, "panels");
        let mut panels = Vec::new();
        if let Some(items) = self.list(data.get("panels"), &panels_path) {
            if items.is_empty() || items.len() > 2 {
                self.issue(&panels_path, "Tiene que tener 1 o 2 paneles");
            }
            for (index, item) in items.iter().enumerate() {
                let at = format!("{panels_path}.{index}");
                let Some(panel) = self.object(Some(item), &at) else {
                    continue;
                };
                let title = self.required(panel, &at, "title", MAX_TITLE);
                let body = self.text(panel, &at, "body", MAX_BODY);
                let cta_label = self.text(panel, &at, "cta_label", MAX_LABEL);
                let cta_href = self.link(panel, &at, "cta_href");
                self.button(&at, &cta_label, &cta_href, "cta_href");
                let image = self.image(panel, &at, "image");
                panels.push(json!({
                    "title": title,
                    "body": body,
                    "cta_label": cta_label,
                    "cta_href": cta_href,
                    "image": image,
                }));
            }
        }
        json!({ "panels": panels })
    }

    fn benefits_section(&mut self, data: &Map<String, Value>, path: &str) -> Value {
        let items_path = join(path, "items");
        let mut out = Vec::new();
        if let Some(items) = self.list(data.get("items"), &items_path) {
            if items.is_empty() || items.len() > 4 {
                self.issue(&items_path, "Tiene que tener de 1 a 4 beneficios");
            }
            for (index, item) in items.iter().enumerate() {
                let at = format!("{items_path}.{index}");
                let Some(entry) = self.object(Some(item), &at) else {
                    continue;
                };
                let icon = self.choice(entry, &at, "icon", &ICONS);
                let title = self.required(entry, &at, "title", MAX_TITLE);
                let detail = self.text(entry, &at, "detail", MAX_DETAIL);
                out.push(json!({ "icon": icon, "title": title, "detail": detail }));
            }
        }
        json!({ "items": out })
    }

    fn image_grid_section(&mut self, data: &Map<String, Value>, path: &str) -> Value {
        let title = self.required(data, path, "title", MAX_TITLE);
        let link_label = self.text(data, path, "link_label", MAX_LABEL);
        let link_href = self.link(data, path, "link_href");
        let items_path = join(path, "items");
        let mut out = Vec::new();
        if let Some(items) = self.list(data.get("items"), &items_path) {
            if items.len() < 2 || items.len() > 4 {
                self.issue(&items_path, "Tiene que tener de 2 a 4 imágenes");
            }
            for (index, item) in items.iter().enumerate() {
                let at = format!("{items_path}.{index}");
                let Some(entry) = self.object(Some(item), &at) else {
                    continue;
                };
                let image = self.image(entry, &at, "image");
                let item_title = self.required(entry, &at, "title", MAX_TITLE);
                let href = self.link(entry, &at, "href");
                out.push(json!({ "image": image, "title": item_title, "href": href }));
            }
        }
        json!({
            "title": title,
            "link_label": link_label,
            "link_href": link_href,
            "items": out,
        })
    }

    fn products_section(&mut self, data: &Map<String, Value>, path: &str) -> Value {
        let title = self.required(data, path, "title", MAX_TITLE);
        let mode = self.choice(data, path, "mode", &MODES);
        let count = match data.get("count").and_then(Value::as_i64) {
            Some(count @ (4 | 8)) => count,
            _ => {
                self.issue(&join(path, "count"), "Tiene que ser 4 u 8");
                4
            }
        };
        let mut product_ids: Vec<String> = Vec::new();
        if mode == "manual" {
            let ids_path = join(path, "product_ids");
            if let Some(items) = self.list(data.get("product_ids"), &ids_path) {
                for (index, item) in items.iter().enumerate() {
                    match item {
                        Value::String(text) => {
                            let id = js_trim(text);
                            if !id.is_empty() && !product_ids.iter().any(|known| known == id) {
                                product_ids.push(id.to_string());
                            }
                        }
                        _ => self.issue(&format!("{ids_path}.{index}"), "Tiene que ser un texto"),
                    }
                }
                if product_ids.is_empty() || product_ids.len() > MAX_MANUAL_PRODUCTS {
                    self.issue(&ids_path, "Elegí de 1 a 8 productos");
                }
            }
        }
        json!({ "title": title, "mode": mode, "count": count, "product_ids": product_ids })
    }

    fn categories_section(&mut self, data: &Map<String, Value>, path: &str) -> Value {
        let title = self.required(data, path, "title", MAX_TITLE);
        json!({ "title": title })
    }

    fn deliveries(&mut self, value: Option<&Value>) -> Vec<Delivery> {
        let path = "delivery_options";
        let Some(items) = self.list(value, path) else {
            return Vec::new();
        };
        if items.len() > MAX_DELIVERIES {
            self.issue(path, &format!("Máximo {MAX_DELIVERIES} entregas"));
        }
        let mut out = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let at = format!("{path}.{index}");
            if let Some(delivery) = self.delivery(item, &at) {
                out.push(delivery);
            }
        }
        out
    }

    fn delivery(&mut self, value: &Value, path: &str) -> Option<Delivery> {
        let map = self.object(Some(value), path)?;
        let id = self.fresh_id(map.get("id"), true);
        let name = self.required(map, path, "name", MAX_DELIVERY_NAME);
        let detail = self.text(map, path, "detail", MAX_DETAIL);
        let kind = self.choice(map, path, "kind", &["pickup", "shipping"]);
        let pricing = self.choice(map, path, "pricing", &["free", "fixed", "arrange"]);
        let active = self.flag(map, path, "active", Some(true));
        let (price, free_from) = if pricing == "fixed" {
            let price = self.amount(map, path, "price", true);
            let free_from = self.amount(map, path, "free_from", false);
            (price, free_from)
        } else {
            (None, None)
        };
        Some(Delivery {
            id,
            name,
            detail: (!detail.is_empty()).then_some(detail),
            kind,
            pricing,
            price,
            free_from,
            active,
        })
    }

    fn amount(
        &mut self,
        map: &Map<String, Value>,
        path: &str,
        key: &str,
        required: bool,
    ) -> Option<Decimal> {
        let at = join(path, key);
        let number = match map.get(key) {
            None | Some(Value::Null) => {
                if required {
                    self.issue(&at, "Es obligatorio");
                }
                return None;
            }
            Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
            Some(_) => {
                self.issue(&at, "Tiene que ser un número");
                return None;
            }
        };
        let Ok(amount) = money::from_f64(number) else {
            self.issue(&at, "Importe inválido");
            return None;
        };
        if amount <= Decimal::ZERO {
            self.issue(&at, "Tiene que ser mayor a 0");
            return None;
        }
        if amount.normalize().scale() > 2 {
            self.issue(&at, "Máximo dos decimales");
            return None;
        }
        if amount > Decimal::new(999_999_999_999, 2) {
            self.issue(&at, "Importe demasiado grande");
            return None;
        }
        Some(amount.normalize())
    }
}
