use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;

use super::options::{OptionKind, Options};
use super::tools::{
    CELL, CURVE, PICTURE, RADIUS, ROTATION, STEP_NUMBER, ToolDefinition, definition,
};

type OptionKey = (&'static str, &'static str);

#[derive(Debug, Default)]
pub struct ToolMemory {
    shortest_side: u32,
    chosen: HashMap<OptionKey, Value>,
    chosen_for_this_image: HashSet<OptionKey>,
}

impl ToolMemory {
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut memory = Self::default();
        let known: BTreeMap<String, BTreeMap<String, Value>> =
            serde_json::from_str(text).unwrap_or_default();
        for (kind, options) in known {
            let Some(tool) = definition(&kind) else {
                continue;
            };
            for (id, value) in options {
                if let Some(spec) = tool.spec(&id).filter(|spec| spec.accepts(&value))
                    && !belongs_to_one_annotation(tool, spec.id)
                {
                    memory.chosen.insert((tool.kind, spec.id), value);
                }
            }
        }
        memory
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        let mut kept: BTreeMap<&str, BTreeMap<&str, &Value>> = BTreeMap::new();
        for ((kind, id), value) in &self.chosen {
            if definition(kind).is_some_and(|tool| !belongs_to_one_annotation(tool, id)) {
                kept.entry(kind).or_default().insert(id, value);
            }
        }
        if kept.is_empty() {
            return String::new();
        }
        serde_json::to_string(&kept).unwrap_or_default()
    }

    #[must_use]
    pub fn differs_from_the_start(&self, tool: &ToolDefinition) -> bool {
        self.options(tool) != tool.starting_options(self.shortest_side)
    }

    pub fn forget(&mut self, tool: &ToolDefinition) {
        self.chosen.retain(|(kind, _), _| *kind != tool.kind);
        self.chosen_for_this_image
            .retain(|(kind, _)| *kind != tool.kind);
    }

    pub fn use_the_chosen_number(&mut self, tool: &ToolDefinition) {
        self.chosen.remove(&(tool.kind, STEP_NUMBER.id));
    }

    pub fn start_an_image(&mut self, shortest_side: u32) {
        self.shortest_side = shortest_side;
        self.chosen.retain(|(_, id), _| *id != STEP_NUMBER.id);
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
            let hides_less = is_the_strength_of_a_mask(spec.id)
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
    is_the_strength_of_a_mask(id)
        || tool.kind == PICTURE.kind
        || id == ROTATION.id
        || id == CURVE.id
        || id == STEP_NUMBER.id
        || tool
            .spec(id)
            .is_some_and(|spec| spec.kind == OptionKind::Text)
}

fn is_the_strength_of_a_mask(id: &str) -> bool {
    [RADIUS.id, CELL.id].contains(&id)
}

fn is_smaller(value: &Value, than: Option<&Value>) -> bool {
    match (value.as_f64(), than.and_then(Value::as_f64)) {
        (Some(value), Some(than)) => value < than,
        _ => false,
    }
}
