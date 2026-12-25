//! workspace: each tool's display mode and connection state, and the activity log.
//!
//! Outside mode is the default — controls no windows, captures no screens.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Display mode for a tool.
/// Serialized lowercase ("outside", ...) to match the UI and `Display`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DisplayMode {
    #[default]
    Outside,
    Inside,
}

impl std::fmt::Display for DisplayMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DisplayMode::Outside => write!(f, "outside"),
            DisplayMode::Inside => write!(f, "inside"),
        }
    }
}

/// State of a single tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolState {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub display_mode: DisplayMode,
    pub connected: bool,
    /// How Taricha reaches the tool: "live" (an add-on inside the running
    /// tool), "program" (a command-line program), "library" (a Python
    /// library) or "files" (files the tool exports).
    #[serde(default)]
    pub link: String,
    /// True when Taricha can open the tool's window or web page.
    #[serde(default)]
    pub opens: bool,
    /// True while the tool's add-on holds a live link to the bridge hub.
    #[serde(default)]
    pub live: bool,
    /// What was found: the program's path, or a note on how to connect.
    #[serde(default)]
    pub detail: Option<String>,
    /// Whether the app is on this computer: "installed", "web" (runs in a
    /// browser), "missing", or "" before the first scan.
    #[serde(default)]
    pub found: String,
    /// Where the app was found, or its web address.
    #[serde(default)]
    pub found_at: Option<String>,
}

/// Global workspace state.
pub struct Workspace {
    tools: HashMap<String, ToolState>,
    activity_log: Vec<String>,
}

impl Workspace {
    pub fn new() -> Self {
        Self {
            tools: HashMap::new(),
            activity_log: Vec::new(),
        }
    }

    /// Register a new tool.
    pub fn register_tool(&mut self, id: String, name: String) {
        self.tools.insert(
            id.clone(),
            ToolState {
                id,
                name,
                version: None,
                display_mode: DisplayMode::Outside,
                opens: false,
                connected: false,
                link: String::new(),
                live: false,
                detail: None,
                found: String::new(),
                found_at: None,
            },
        );
    }

    /// Set the display mode for a tool.
    pub fn set_display_mode(&mut self, tool_id: &str, mode: DisplayMode) -> Result<()> {
        self.update_tool(tool_id, |tool| tool.display_mode = mode)
    }

    /// The user clicked Connect or Disconnect.
    pub fn set_connected(&mut self, tool_id: &str, connected: bool) -> Result<()> {
        self.update_tool(tool_id, |tool| tool.connected = connected)
    }

    /// Get activity log entries.
    pub fn get_activity_log(&self) -> Vec<String> {
        self.activity_log.clone()
    }

    /// Clear activity log.
    pub fn clear_activity_log(&mut self) {
        self.activity_log.clear();
    }

    /// Log an activity entry.
    pub fn log_activity(&mut self, entry: String) {
        self.activity_log.push(entry);
        if self.activity_log.len() > 100 {
            self.activity_log.remove(0);
        }
    }

    /// Get all tools.
    pub fn get_tools(&self) -> Vec<&ToolState> {
        self.tools.values().collect()
    }

    /// Get a specific tool.
    pub fn get_tool(&self, tool_id: &str) -> Option<&ToolState> {
        self.tools.get(tool_id)
    }

    /// Change any of a tool's link fields.
    pub fn update_tool(&mut self, tool_id: &str, f: impl FnOnce(&mut ToolState)) -> Result<()> {
        f(self.tools.get_mut(tool_id).with_context(|| format!("tool not found: {tool_id}"))?);
        Ok(())
    }
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_mode_is_outside() {
        let mut ws = Workspace::new();
        ws.register_tool("blender".into(), "Blender".into());
        assert_eq!(ws.get_tool("blender").unwrap().display_mode, DisplayMode::Outside);
    }

    #[test]
    fn set_and_get_display_mode() {
        let mut ws = Workspace::new();
        ws.register_tool("blender".into(), "Blender".into());
        ws.set_display_mode("blender", DisplayMode::Inside).unwrap();
        assert_eq!(ws.get_tool("blender").unwrap().display_mode, DisplayMode::Inside);
    }

    #[test]
    fn unknown_tool_errors() {
        let mut ws = Workspace::new();
        assert!(ws.set_display_mode("missing", DisplayMode::Inside).is_err());
    }

    #[test]
    fn set_connected() {
        let mut ws = Workspace::new();
        ws.register_tool("blender".into(), "Blender".into());
        ws.set_connected("blender", true).unwrap();
        assert!(ws.get_tool("blender").unwrap().connected);
    }

    #[test]
    fn activity_log() {
        let mut ws = Workspace::new();
        ws.log_activity("test event".into());
        assert_eq!(ws.get_activity_log(), vec!["test event".to_string()]);
        ws.clear_activity_log();
        assert!(ws.get_activity_log().is_empty());
    }
}
