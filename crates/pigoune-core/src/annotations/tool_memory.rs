use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::options::{OptionKind, Options};
use super::tools::{CELL, CURVE, RADIUS, ROTATION, ToolDefinition};

type OptionKey = (&'static str, &'static str);

#[derive(Debug, Default)]
pub struct ToolMemory {
    shortest_side: u32,
    chosen: HashMap<OptionKey, Value>,
    chosen_for_this_image: HashSet<OptionKey>,
}

impl ToolMemory {
    pub fn start_an_image(&mut self, shortest_side: u32) {
        self.shortest_side = shortest_side;
        self.chosen_for_this_image.clear();
    }

    pub fn choose(&mut self, tool: &ToolDefinition, id: &str, value: &Value) {
        if let Some(spec) = tool.spec(id).filter(|spec| spec.accepts(value)) {
            let key = (tool.kind, spec.id);
            self.chosen.insert(key, value.clone());
            self.chosen_for_this_image.insert(key);
        }
    }

    pub fn follow_annotation(&mut self, tool: &ToolDefinition, id: &str, value: &Value) {
        if !belongs_to_one_annotation(tool, id) {
            self.choose(tool, id, value);
        }
    }

    #[must_use]
    pub fn options(&self, tool: &ToolDefinition) -> Options {
        let mut options = tool.starting_options(self.shortest_side);
        for spec in tool.options {
            let key = (tool.kind, spec.id);
            let Some(value) = self.chosen.get(&key) else {
                continue;
            };
            let hides_less = [RADIUS.id, CELL.id].contains(&spec.id)
                && !self.chosen_for_this_image.contains(&key)
                && is_smaller(value, options.get(spec.id));
            if !hides_less {
                options.set(spec.id, value.clone());
            }
        }
        options
    }
}

fn belongs_to_one_annotation(tool: &ToolDefinition, id: &str) -> bool {
    tool.hides_content
        || id == ROTATION.id
        || id == CURVE.id
        || tool
            .spec(id)
            .is_some_and(|spec| spec.kind == OptionKind::Text)
}

fn is_smaller(value: &Value, than: Option<&Value>) -> bool {
    match (value.as_f64(), than.and_then(Value::as_f64)) {
        (Some(value), Some(than)) => value < than,
        _ => false,
    }
}
