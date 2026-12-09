//! Tiny v2 mapping parser and class/method remapper.

use std::collections::HashMap;

/// Parsed Tiny v2 mapping table (`from_ns` -> `to_ns`, e.g. `intermediary` -> `named`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TinyV2Mappings {
    pub from_namespace: String,
    pub to_namespace: String,
    classes: HashMap<String, String>,
    methods: HashMap<(String, String, String), String>,
    fields: HashMap<(String, String, String), String>,
}

impl TinyV2Mappings {
    /// Parses a Tiny v2 mapping string into a lookup table.
    pub fn parse(input: &str) -> Result<Self, String> {
        let mut lines = input.lines();
        let header = lines
            .next()
            .ok_or_else(|| "empty Tiny v2 mapping file".to_string())?;
        let header_parts: Vec<&str> = header.split('\t').collect();
        if header_parts.len() < 5 || header_parts[0] != "tiny" || header_parts[1] != "2" {
            return Err("invalid Tiny v2 header".to_string());
        }

        let mut table = Self {
            from_namespace: header_parts[3].to_string(),
            to_namespace: header_parts[4].to_string(),
            ..Default::default()
        };

        let mut current_class: Option<String> = None;

        for raw_line in lines {
            if raw_line.trim().is_empty() {
                continue;
            }
            if raw_line.starts_with("c\t") {
                let parts: Vec<&str> = raw_line.split('\t').collect();
                if parts.len() >= 3 {
                    let from = parts[1].to_string();
                    let to = parts[2].to_string();
                    current_class = Some(from.clone());
                    table.classes.insert(from, to);
                }
            } else if raw_line.starts_with("\tm\t") {
                let parts: Vec<&str> = raw_line.split('\t').collect();
                if parts.len() >= 5 {
                    if let Some(ref cls) = current_class {
                        table.methods.insert(
                            (cls.clone(), parts[3].to_string(), parts[2].to_string()),
                            parts[4].to_string(),
                        );
                    }
                }
            } else if raw_line.starts_with("\tf\t") {
                let parts: Vec<&str> = raw_line.split('\t').collect();
                if parts.len() >= 5 {
                    if let Some(ref cls) = current_class {
                        table.fields.insert(
                            (cls.clone(), parts[3].to_string(), parts[2].to_string()),
                            parts[4].to_string(),
                        );
                    }
                }
            }
        }

        Ok(table)
    }

    /// Remaps an internal JVM class name (e.g. `net/minecraft/class_123`).
    pub fn remap_class<'a>(&'a self, name: &'a str) -> &'a str {
        self.classes.get(name).map(String::as_str).unwrap_or(name)
    }

    /// Remaps a method name given its owning class, original name, and JVM descriptor.
    pub fn remap_method<'a>(
        &'a self,
        owner_class: &str,
        method_name: &'a str,
        descriptor: &str,
    ) -> &'a str {
        self.methods
            .get(&(
                owner_class.to_string(),
                method_name.to_string(),
                descriptor.to_string(),
            ))
            .map(String::as_str)
            .unwrap_or(method_name)
    }
}
