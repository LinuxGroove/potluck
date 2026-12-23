//! What a game offers its players to have for good (`[products.id]` in
//! potluck.toml): read and checked the same way by the game and the market.
//! There's no price here: that's the market's to know, and for now
//! everything is free.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The most a creation offers.
pub const MOST: usize = 20;
/// What a product can be, and what it says on the way to having it.
pub const KINDS: &[(&str, &str)] = &[("pass", "A pass"), ("item", "Something to wear or use")];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Product {
    pub name: String,
    /// "pass", which opens a part of the game, or "item".
    pub kind: String,
    /// What it does, in a line.
    pub about: String,
    /// One of the creation's own `[pictures]`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub picture: String,
}

pub type Products = BTreeMap<String, Product>;

pub fn kind(key: &str) -> Option<&'static str> {
    KINDS.iter().find(|k| k.0 == key).map(|k| k.1)
}

/// What's wrong with a creation's products. `picture` says whether it has a
/// picture by that name.
pub fn problems(products: &Products, picture: impl Fn(&str) -> bool) -> Vec<String> {
    let mut out = vec![];
    if products.len() > MOST {
        out.push(format!("it offers {} things, and the most is {MOST}", products.len()));
    }
    for (id, p) in products {
        if id.is_empty() || id.len() > 24 || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            out.push(format!("a name under [products] is 1 to 24 small letters, numbers or _ (not \"{}\")", id.chars().take(24).collect::<String>()));
            continue;
        }
        let long = |s: &str, most: usize| s.trim().is_empty() || s.chars().count() > most || s.chars().any(char::is_control);
        if long(&p.name, 40) {
            out.push(format!("products.{id} needs a name of up to 40 letters"));
        }
        if long(&p.about, 120) {
            out.push(format!("products.{id} needs an about: what it does, in up to 120 letters"));
        }
        if p.kind == "tip" {
            out.push(format!("products.{id}: tips aren't here yet"));
        } else if kind(&p.kind).is_none() {
            out.push(format!("products.{id}: its kind is \"pass\" (opens a part of the game) or \"item\" (something to wear or use)"));
        }
        if !p.picture.is_empty() && !picture(&p.picture) {
            out.push(format!("products.{id}: there's no [pictures.{}]", p.picture));
        }
    }
    out
}

/// Whether a creation under a license may ask money for what it offers, once
/// that's possible (docs/creator-terms.md): it has to be the maker's own to
/// sell. `remix` is whether it was made from someone else's.
pub fn may_sell(license: &str, remix: Option<&str>) -> Result<(), &'static str> {
    let free_only = |l: &str| l.to_uppercase().split(['-', ' ']).any(|p| p == "NC");
    if free_only(license) {
        return Err("its license says it isn't for making money with");
    }
    if remix.is_some_and(free_only) {
        return Err("what it was remixed from says it isn't for making money with");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_game_offers_is_said_plainly() {
        let read = |t: &str| toml::from_str::<BTreeMap<String, Products>>(t).unwrap().remove("products").unwrap();
        let good = read("[products.moon_map]\nname = \"The moon\"\nkind = \"pass\"\nabout = \"One more map to play\"\npicture = \"moon\"\n");
        assert!(problems(&good, |p| p == "moon").is_empty());
        assert!(problems(&good, |_| false)[0].contains("[pictures.moon]"));
        let bad = read("[products.Moon]\nname = \"x\"\n[products.a]\nkind = \"tip\"\n[products.b]\nname = \"B\"\nabout = \"b\"\nkind = \"loot box\"\n");
        let p = problems(&bad, |_| true).join("\n");
        assert!(p.contains("not \"Moon\"") && p.contains("tips aren't here yet") && p.contains("products.b: its kind"), "{p}");
    }

    #[test]
    fn a_license_decides_what_could_be_sold() {
        assert!(may_sell("CC-BY-4.0", None).is_ok() && may_sell("CC-BY-4.0", Some("CC0-1.0")).is_ok());
        assert!(may_sell("CC-BY-NC-4.0", None).is_err() && may_sell("CC-BY-4.0", Some("CC-BY-NC-SA-4.0")).is_err());
    }
}
