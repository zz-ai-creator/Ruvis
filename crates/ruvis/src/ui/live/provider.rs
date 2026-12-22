//! Framework-neutral JSON trees. No code, paths or callbacks are evaluated.
use super::*;
use std::collections::{BTreeMap, HashSet};

#[derive(Default)]
pub(super) struct Providers {
    pub(super) revision: u64,
    tables: BTreeMap<String, Value>,
    mapped: HashSet<String>,
}

fn label(v: &Value) -> Result<&str, Error> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
        .ok_or(Error::Invalid)
}

fn validate(report: &Value, native: &HashSet<String>) -> Result<(), Error> {
    if report["version"] != 1 {
        return Err(Error::Invalid);
    }
    let mut caps = HashSet::new();
    for v in report["capabilities"].as_array().ok_or(Error::Invalid)? {
        if !caps.insert(label(v)?) {
            return Err(Error::Invalid);
        }
    }
    let mut components = HashSet::new();
    for table in ["components", "elements"] {
        let mut ids = HashSet::new();
        let rows = report[table].as_array().ok_or(Error::Invalid)?;
        if !rows.is_empty() && !caps.contains(table) {
            return Err(Error::Invalid);
        }
        for row in rows {
            let key = label(&row["id"])?;
            label(&row["name"])?;
            if (!row["parent"].is_null() && !ids.contains(label(&row["parent"])?))
                || !ids.insert(key)
            {
                return Err(Error::Invalid);
            }
            if table == "elements"
                && !row["component"].is_null()
                && !components.contains(label(&row["component"])?)
            {
                return Err(Error::Invalid);
            }
            for node in row["nativeNodes"].as_array().ok_or(Error::Invalid)? {
                if !native.contains(label(node)?) {
                    return Err(Error::Invalid);
                }
            }
        }
        if table == "components" {
            components = ids;
        }
    }
    Ok(())
}

impl Providers {
    fn index(&mut self) {
        self.mapped.clear();
        for report in self.tables.values() {
            for table in ["components", "elements"] {
                for row in report[table].as_array().unwrap() {
                    for n in row["nativeNodes"].as_array().unwrap() {
                        self.mapped.insert(n.as_str().unwrap().to_owned());
                    }
                }
            }
        }
    }
    pub(super) fn forget(&mut self, h: Handle) {
        if !self.mapped.is_empty() && self.mapped.remove(&id(h)) {
            self.revision += 1;
        }
    }
}

impl Scene {
    /// Publish one framework's read-only trees after [Scene::start_inspector].
    /// Supply version 1, capabilities, components and elements in parent-first
    /// order. Rows have string id and name, optional parent and a nativeNodes
    /// array of [Scene::inspect_id] values. Pass None to remove this provider.
    /// Only publish explicitly authorized, redacted data. Reports are visible
    /// to authenticated clients and retained across client reconnects.
    pub fn set_inspector_provider(
        &mut self,
        name: &str,
        report: Option<Value>,
    ) -> Result<(), Error> {
        if name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        {
            return Err(Error::Invalid);
        }
        let p = &mut self.live.as_mut().ok_or(Error::Invalid)?.providers;
        if p.tables.get(name) == report.as_ref() {
            return Ok(());
        }
        if let Some(data) = report {
            if (!p.tables.contains_key(name) && p.tables.len() >= 8)
                || serde_json::to_vec(&data).map_err(|_| Error::Invalid)?.len() > 8 * 1024 * 1024
            {
                return Err(Error::Invalid);
            }
            let native = self.nodes.keys().map(|&k| id(Handle(self.id, k))).collect();
            validate(&data, &native)?;
            p.tables.insert(name.to_owned(), data);
        } else {
            p.tables.remove(name);
        }
        p.index();
        p.revision += 1;
        Ok(())
    }

    pub(super) fn inspector_providers(&self) -> Value {
        let p = &self.live.as_ref().unwrap().providers;
        let native: HashSet<_> = self.nodes.keys().map(|&n| id(Handle(self.id, n))).collect();
        let mut data = json!({"revision":p.revision,"providers":p.tables});
        for report in data["providers"].as_object_mut().unwrap().values_mut() {
            for table in ["components", "elements"] {
                for row in report[table].as_array_mut().unwrap() {
                    row["nativeNodes"]
                        .as_array_mut()
                        .unwrap()
                        .retain(|k| native.contains(k.as_str().unwrap()));
                }
            }
        }
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_atomic_provider_replacement_and_unmount() {
        let mut scene = Scene::new(80, 40, 1.).unwrap();
        assert!(scene.set_inspector_provider("app", None).is_err());
        scene.start_inspector().unwrap();
        let h = scene
            .append(scene.root(), Default::default(), Visual::Empty)
            .unwrap();
        let report = json!({"version":1,"capabilities":["components","elements"],"components":[{"id":"c","name":"Row","nativeNodes":[id(h)]}],"elements":[{"id":"e","component":"c","name":"span","nativeNodes":[id(h)]}]});
        scene
            .set_inspector_provider("app", Some(report.clone()))
            .unwrap();
        let before = scene.inspector_providers();
        for (field, value) in [
            ("parent", json!("e")),
            ("component", json!("missing")),
            ("nativeNodes", json!(["missing"])),
        ] {
            let mut bad = report.clone();
            bad["elements"][0][field] = value;
            assert!(scene.set_inspector_provider("app", Some(bad)).is_err());
        }
        scene.set_inspector_provider("app", Some(report)).unwrap();
        assert_eq!(before, scene.inspector_providers());
        scene.remove(h).unwrap();
        assert_eq!(
            scene.inspector_providers()["providers"]["app"]["elements"][0]["nativeNodes"],
            json!([])
        );
        scene.set_inspector_provider("app", None).unwrap();
        assert_eq!(scene.inspector_providers()["providers"], json!({}));
    }
}
