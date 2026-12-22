use serde_json::Value as V;
use std::collections::{HashMap, HashSet};

pub fn text(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
pub fn list(v: &V) -> &[V] {
    v.as_array().map_or(&[], Vec::as_slice)
}
pub fn label(v: &V) -> String {
    match v {
        V::Null => "—".into(),
        V::String(s) => s.clone(),
        V::Array(a) => a.iter().map(label).collect::<Vec<_>>().join("   "),
        _ => v.to_string(),
    }
}

#[derive(Clone, Copy, Default, Eq, PartialEq, Debug)]
pub enum Tree {
    Components,
    Elements,
    #[default]
    Native,
}
impl Tree {
    pub fn key(self) -> &'static str {
        match self {
            Self::Components => "components",
            Self::Elements => "elements",
            Self::Native => "nodes",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Components => "Components",
            Self::Elements => "Elements",
            Self::Native => "Native",
        }
    }
}

pub struct Row<'a> {
    pub item: &'a V,
    pub id: &'a str,
    pub title: &'a str,
    pub depth: usize,
    pub branch: bool,
}
pub struct Model<'a> {
    pub snapshot: &'a V,
    pub provider: &'a V,
    pub frames: &'a [V],
    pub providers: Vec<&'a str>,
}
impl<'a> Model<'a> {
    pub fn new(data: &'a V, index: usize) -> Self {
        let providers: Vec<_> = data["providers"]
            .as_object()
            .into_iter()
            .flat_map(|p| p.keys().map(String::as_str))
            .collect();
        let provider = providers
            .get(index)
            .map_or(&V::Null, |k| &data["providers"][*k]);
        Self {
            snapshot: &data["snapshot"],
            provider,
            frames: list(&data["frames"]),
            providers,
        }
    }
    pub fn rows(&self, tree: Tree) -> &'a [V] {
        list(if tree == Tree::Native {
            &self.snapshot["nodes"]
        } else {
            &self.provider[tree.key()]
        })
    }
    pub fn has(&self, tree: Tree) -> bool {
        tree == Tree::Native
            || list(&self.provider["capabilities"])
                .iter()
                .any(|s| s == tree.key())
    }
    pub fn get(&self, tree: Tree, id: &str) -> Option<&'a V> {
        self.rows(tree).iter().find(|r| r["id"] == id)
    }
    pub fn draw(&self, id: &str) -> Option<&'a V> {
        list(&self.snapshot["draw"]).iter().find(|r| r["id"] == id)
    }
    pub fn logical(&self, tree: Tree, native: &str) -> Option<&'a V> {
        let mut id = native;
        while !id.is_empty() {
            let node = self.get(Tree::Native, id)?;
            if tree == Tree::Native {
                return Some(node);
            }
            if let Some(row) = self
                .rows(tree)
                .iter()
                .rev()
                .find(|r| list(&r["nativeNodes"]).iter().any(|k| k == id))
            {
                return Some(row);
            }
            if tree == Tree::Components
                && let Some(e) = self
                    .rows(Tree::Elements)
                    .iter()
                    .rev()
                    .find(|r| list(&r["nativeNodes"]).iter().any(|k| k == id))
                && let Some(c) = self.get(tree, text(&e["component"]))
            {
                return Some(c);
            }
            id = text(&node["parent"]);
            // A malformed offline file must not create an infinite loop.
            if !id.is_empty()
                && self
                    .get(Tree::Native, id)
                    .is_none_or(|p| p["depth"].as_u64() >= node["depth"].as_u64())
            {
                break;
            }
        }
        None
    }
    pub fn natives(&self, tree: Tree, row: &'a V) -> Vec<&'a str> {
        if tree == Tree::Native {
            return vec![text(&row["id"])];
        }
        let mut ids: Vec<_> = list(&row["nativeNodes"]).iter().map(text).collect();
        if ids.is_empty() && tree == Tree::Components {
            for e in self
                .rows(Tree::Elements)
                .iter()
                .filter(|e| e["component"] == row["id"])
            {
                ids.extend(list(&e["nativeNodes"]).iter().map(text));
            }
        }
        ids
    }
    pub fn tree(&self, tree: Tree, closed: &HashSet<String>, query: &str) -> Vec<Row<'a>> {
        let mut children: HashMap<&str, Vec<&V>> = HashMap::new();
        for row in self.rows(tree) {
            children.entry(text(&row["parent"])).or_default().push(row);
        }
        let query = query.to_lowercase();
        let mut stack = vec![("", 0usize)];
        let mut out = vec![];
        let mut seen = HashSet::new();
        let mut nodes = HashMap::new();
        for r in self.rows(tree) {
            nodes.insert(text(&r["id"]), r);
        }
        while let Some((id, depth)) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Some(&item) = nodes.get(id) {
                let title = if tree == Tree::Native {
                    item["role"].as_str().unwrap_or(text(&item["kind"]))
                } else {
                    text(&item["name"])
                };
                if query.is_empty()
                    || title.to_lowercase().contains(&query)
                    || id.to_lowercase().contains(&query)
                    || text(&item["source"]["file"])
                        .to_lowercase()
                        .contains(&query)
                {
                    out.push(Row {
                        item,
                        id,
                        title,
                        depth: depth.saturating_sub(1),
                        branch: children.contains_key(id),
                    });
                }
                if query.is_empty() && closed.contains(id) {
                    continue;
                }
            }
            if let Some(group) = children.get(id) {
                stack.extend(group.iter().rev().map(|r| (text(&r["id"]), depth + 1)))
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn three_trees_keep_separate_ids_and_resolve_anonymous_descendants() {
        let data = json!({"providers":{"ext":{"capabilities":["components","elements"],
            "components":[{"id":"1","name":"List","nativeNodes":[]}],
            "elements":[{"id":"1","component":"1","name":"div","nativeNodes":["a","b"]}]}},
            "snapshot":{"nodes":[{"id":"a","depth":0},{"id":"b","parent":"a","depth":1},{"id":"c","parent":"b","depth":2}]}});
        let m = Model::new(&data, 0);
        let c = m.logical(Tree::Components, "c").unwrap();
        assert_eq!(m.natives(Tree::Components, c), ["a", "b"]);
        assert_eq!(m.logical(Tree::Elements, "b").unwrap()["name"], "div");
        assert!(m.logical(Tree::Elements, "removed").is_none());
        let closed = HashSet::from(["a".into()]);
        assert_eq!(m.tree(Tree::Native, &closed, "").len(), 1);
        assert_eq!(m.tree(Tree::Native, &closed, "c")[0].depth, 2);
    }
}
