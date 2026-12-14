#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Journal {
    pub copies: Vec<(String, u32)>,
    pub sets: Vec<(String, String, String)>,
    pub classes: Vec<(String, String, bool)>,
}

impl Journal {
    pub fn set(&mut self, name: &str, property: &str, value: &str) {
        match self.sets.iter_mut().find(|(known, known_property, _)| known == name && known_property == property) {
            Some(entry) => entry.2 = value.to_string(),
            None => self.sets.push((name.to_string(), property.to_string(), value.to_string())),
        }
    }

    pub fn class(&mut self, name: &str, class: &str, on: bool) {
        match self.classes.iter_mut().find(|(known, known_class, _)| known == name && known_class == class) {
            Some(entry) => entry.2 = on,
            None => self.classes.push((name.to_string(), class.to_string(), on)),
        }
    }

    pub fn copy(&mut self, template: &str, number: u32) {
        if !self.copies.iter().any(|(known, known_number)| known == template && *known_number == number) {
            self.copies.push((template.to_string(), number));
        }
    }

    pub fn remove(&mut self, copy: &str, keys: &[String]) {
        self.copies.retain(|(template, number)| format!("{template}#{number}") != copy);
        self.sets.retain(|(name, _, _)| name != copy && !keys.contains(name));
        self.classes.retain(|(name, _, _)| name != copy && !keys.contains(name));
    }
}
