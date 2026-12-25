//! `[looks]` of `config.toml`: whether Quick CSS ([`super::quick`]) is on, and the icon pack in use
//! ([`super::icon_packs`]).
//!
//! ```toml
//! [looks]
//! quick_css = false      # keeps quick.css and does not apply it; on without the key
//! icon_pack = "outline"  # a folder of PhoeCord's icon-packs folder; Discord's icons without it
//! ```

use phoecord_transport::config::Config;

/// The table in `config.toml`.
pub const TABLE: &str = "looks";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Looks {
    pub quick_css: bool,
    pub icon_pack: Option<String>,
}

/// What the user changed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Edit {
    QuickCss(bool),
    IconPack(Option<String>),
}

impl Looks {
    pub fn read(config: &Config) -> Looks {
        let table = config.extra.get(TABLE).and_then(|t| t.as_table());
        let quick = table.and_then(|t| t.get("quick_css")?.as_bool());
        let pack = table.and_then(|t| t.get("icon_pack")?.as_str());
        Looks {
            quick_css: quick.unwrap_or(true),
            icon_pack: pack
                .filter(|id| crate::ui::themes::is_bare_id(id))
                .map(str::to_owned),
        }
    }
}

/// `edit` applied to `config`.
pub fn apply(config: &mut Config, edit: &Edit) {
    let empty = || toml::Value::Table(toml::Table::new());
    let table = config.extra.entry(TABLE).or_insert_with(empty);
    if !table.is_table() {
        *table = empty();
    }
    let Some(table) = table.as_table_mut() else {
        return;
    };
    match edit {
        Edit::QuickCss(on) => {
            table.insert("quick_css".into(), toml::Value::Boolean(*on));
        }
        Edit::IconPack(Some(id)) => {
            table.insert("icon_pack".into(), toml::Value::String(id.clone()));
        }
        Edit::IconPack(None) => {
            table.remove("icon_pack");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_looks_are_kept_in_the_config() {
        let mut config = Config::default();
        let looks = Looks::read(&config);
        assert_eq!((looks.quick_css, looks.icon_pack), (true, None));
        apply(&mut config, &Edit::QuickCss(false));
        apply(&mut config, &Edit::IconPack(Some("outline".into())));
        let text = toml::to_string(&config).unwrap();
        let read = Looks::read(&toml::from_str(&text).unwrap());
        assert_eq!(read.icon_pack.as_deref(), Some("outline"));
        assert!(!read.quick_css);
        apply(&mut config, &Edit::IconPack(None));
        assert_eq!(Looks::read(&config).icon_pack, None);
        apply(&mut config, &Edit::IconPack(Some("../up".into())));
        assert_eq!(Looks::read(&config).icon_pack, None);
    }
}
