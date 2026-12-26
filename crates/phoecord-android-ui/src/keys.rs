//! The numbers this build gives the properties and events of views, from the table in its dex
//! (`phoecord-android-bridge`, `view_names`), and what kind of value each of them holds.

use crate::ops::{Op, Value};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Bool,
    /// A whole number, a colour among them.
    Int,
    Float,
    Text,
    /// A number, or a word such as `fill`.
    Size,
    Rect,
    List,
    /// An event, or a property we only look for.
    Any,
}

impl Kind {
    /// `None`: an empty value tells nothing.
    fn holds(self, value: &Value<'_>) -> Option<bool> {
        Some(match (self, value) {
            (_, Value::Null) | (Kind::Any, _) => return None,
            (Kind::Bool, Value::Bool(_))
            | (Kind::Int, Value::I32(_) | Value::I64(_))
            | (Kind::Float | Kind::Size, Value::F64(_))
            | (Kind::Text | Kind::Size, Value::Str(_))
            | (Kind::Rect, Value::Rect(_))
            | (Kind::List, Value::List(_)) => true,
            _ => false,
        })
    }
}

macro_rules! keys {
    ($($field:ident = $name:literal: $kind:ident,)*) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct Keys { $(pub $field: u16,)* }

        impl Keys {
            const WANTED: &[(&str, Kind)] = &[$(($name, Kind::$kind),)*];

            fn from_numbers(numbers: &[u16]) -> Option<Keys> {
                let mut numbers = numbers.iter();
                Some(Keys { $($field: *numbers.next()?,)* })
            }

            fn numbers(&self) -> Vec<u16> {
                vec![$(self.$field,)*]
            }
        }
    };
}

keys! {
    absolute = "absolute": Bool,
    checked = "accessibilityChecked": Bool,
    a11y_hidden = "accessibilityHidden": Bool,
    a11y_id = "accessibilityId": Text,
    a11y_label = "accessibilityLabel": Text,
    active_background = "activeBackground": Int,
    align = "align": Text,
    background = "background": Int,
    border_color = "borderColor": Int,
    border_width = "borderWidth": Float,
    clip = "clip": Bool,
    color = "color": Int,
    direction = "direction": Text,
    first = "first": Any,
    flex = "flex": Float,
    font_size = "fontSize": Float,
    font_weight = "fontWeight": Int,
    full_screen_back = "fullScreenBack": Bool,
    gap = "gap": Float,
    gravity = "gravity": Text,
    height = "height": Size,
    hit_slop = "hitSlop": Float,
    index = "index": Int,
    justify = "justify": Text,
    line_height = "lineHeight": Float,
    margin = "margin": Rect,
    max_lines = "maxLines": Int,
    min_height = "minHeight": Float,
    navigate = "navigate": Any,
    on = "on": List,
    padding = "padding": Rect,
    padding_box = "paddingBox": Bool,
    pane_title = "paneTitle": Text,
    presentation = "presentation": Any,
    press = "press": Any,
    radius = "radius": Float,
    role = "role": Text,
    // A word for pictures, a number for the rest.
    scale = "scale": Any,
    stack_header = "stackHeader": Any,
    text = "text": Text,
    tint = "tint": Int,
    translate_x = "translateX": Float,
    uikit_push = "uikitPush": Any,
    uri = "uri": Text,
    width = "width": Size,
}

impl Keys {
    pub fn names() -> impl Iterator<Item = &'static str> {
        Self::WANTED.iter().map(|(name, _)| *name)
    }

    /// The number of a name is its place in the table. The error names what is missing or there
    /// twice.
    pub fn from_table(table: &[String]) -> Result<Keys, String> {
        let mut numbers = Vec::new();
        let mut wrong = Vec::new();
        for (name, _) in Self::WANTED {
            let mut at = table.iter().enumerate().filter(|(_, n)| n == name);
            match (at.next().map(|(i, _)| u16::try_from(i)), at.next()) {
                (Some(Ok(number)), None) => numbers.push(number),
                _ => wrong.push(*name),
            }
        }
        if !wrong.is_empty() {
            return Err(format!("not once in the table: {}", wrong.join(", ")));
        }
        Self::from_numbers(&numbers).ok_or_else(|| "too few names".into())
    }

    /// A property that never holds in `ops` what it should: the table is not this build's.
    pub fn misfit<'o, 'a: 'o>(
        &self,
        ops: impl Iterator<Item = &'o Op<'a>>,
    ) -> Option<&'static str> {
        let numbers = self.numbers();
        let mut seen = vec![(false, false); numbers.len()];
        for op in ops {
            let (Op::Create { props, .. } | Op::Update { props, .. }) = op else {
                continue;
            };
            for (key, value) in props {
                let Some(at) = numbers.iter().position(|n| n == key) else {
                    continue;
                };
                match Self::WANTED[at].1.holds(value) {
                    Some(true) => seen[at].0 = true,
                    Some(false) => seen[at].1 = true,
                    None => {}
                }
            }
        }
        let bad = seen.iter().position(|&(right, wrong)| wrong && !right)?;
        Some(Self::WANTED[bad].0)
    }

    /// Made up, for tests: the names in their order here, after a few others.
    #[cfg(test)]
    pub fn sample_table() -> Vec<String> {
        let names = Self::names().map(String::from);
        ["other", "another"]
            .map(String::from)
            .into_iter()
            .chain(names)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_the_place_in_the_table() {
        let mut table = Keys::sample_table();
        let keys = Keys::from_table(&table).unwrap();
        assert_eq!((keys.absolute, keys.checked), (2, 3));
        assert_eq!(table[usize::from(keys.width)], "width");
        table.push("press".into());
        table.retain(|n| n != "uri");
        assert_eq!(
            Keys::from_table(&table).unwrap_err(),
            "not once in the table: press, uri"
        );
    }

    #[test]
    fn a_shifted_table_is_noticed() {
        let keys = Keys::from_table(&Keys::sample_table()).unwrap();
        let op = |key, value| Op::Update {
            id: 1,
            props: vec![(key, value)],
        };
        let mut ops = vec![
            op(keys.text, Value::Str("a".into())),
            op(keys.text, Value::Null),
            op(keys.width, Value::F64(1.0)),
            op(keys.width, Value::Str("fill".into())),
            op(9999, Value::Other),
        ];
        assert_eq!(keys.misfit(ops.iter()), None);
        ops.push(op(keys.width, Value::Other));
        assert_eq!(keys.misfit(ops.iter()), None, "right elsewhere");
        ops.push(op(keys.color, Value::Str("a".into())));
        assert_eq!(keys.misfit(ops.iter()), Some("color"));
    }
}
