//! The groups connections are sorted into, in the order the rail shows
//! them, kept in `groups.toml`. A connection names its group by the group's
//! name, as it always has, so a version of Mote from before this file still
//! reads the connections; one that names no group is in the default group,
//! which is always there. A group a connection names and the file lacks (an
//! import, or an edit by an older version) is added when it is found.

use serde::{Deserialize, Serialize};

use crate::connection::Connection;
use crate::i18n::i18n;

/// The colors offered for a group, from the GNOME palette, beside one of the
/// user's own; each new group takes the next one not in use.
pub(crate) const PALETTE: [&str; 10] = [
    "#3584e4", "#2190a4", "#3a944a", "#c88800", "#ed5b00", "#e62d42", "#d56199", "#9141ac",
    "#6f8396", "#986a44",
];

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Group {
    /// The name its connections carry. The default group's is only for
    /// show, and empty until it is renamed: its connections carry none.
    pub(crate) name: String,
    #[serde(rename = "default", skip_serializing_if = "std::ops::Not::not")]
    pub(crate) is_default: bool,
    pub(crate) color: String,
    /// An emoji or an image shown in place of its initials, by the name it
    /// is kept under (see `ui::avatar`); empty for none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) picture: String,
    /// The picture is an image of the user's, which fills the circle. An
    /// emoji sits on the color.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) fills: bool,
}

impl Group {
    /// What its connections have as their group.
    pub(crate) fn key(&self) -> &str {
        if self.is_default { "" } else { &self.name }
    }

    /// What it is called on screen.
    pub(crate) fn title(&self) -> String {
        if self.is_default && self.name.is_empty() {
            i18n("Default")
        } else {
            self.name.clone()
        }
    }
}

/// Up to two letters standing for a name: "Home Lab" is HL, "Office" OF.
fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let letters: String = match words.as_slice() {
        [] => "?".into(),
        [one] => one.chars().take(2).collect(),
        [a, b, ..] => a.chars().take(1).chain(b.chars().take(1)).collect(),
    };
    letters.to_uppercase()
}

/// The letters of each group's circle, in the order of `names`. Where two
/// names would read the same, the later one takes a letter further on as
/// its second: Default is DE, and Dev after it DV.
pub(crate) fn letters(names: &[String]) -> Vec<String> {
    let mut all: Vec<String> = Vec::with_capacity(names.len());
    for name in names {
        let plain = initials(name);
        let mut chars = name.chars().filter(|c| c.is_alphanumeric());
        let first = chars.next();
        let distinct = std::iter::once(plain.clone())
            .chain(
                chars.filter_map(|c| Some([first?, c].iter().collect::<String>().to_uppercase())),
            )
            .find(|letters| !all.contains(letters));
        all.push(distinct.unwrap_or(plain));
    }
    all
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Every group, the default one among them wherever it was dragged.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Groups(Vec<Group>);

impl Groups {
    /// The groups as saved. Follow with [`Self::reconcile`], which puts in
    /// what is missing: a new install's default group, to begin with.
    pub(crate) fn new(saved: Vec<Group>) -> Self {
        Self(saved)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Group> {
        self.0.iter()
    }

    pub(crate) fn as_slice(&self) -> &[Group] {
        &self.0
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Group> {
        self.0.iter().find(|g| g.key() == key)
    }

    pub(crate) fn position(&self, key: &str) -> Option<usize> {
        self.0.iter().position(|g| g.key() == key)
    }

    /// The key of the group called `name`, spelled as that group is
    /// whatever the case typed; or `name` itself, trimmed, for a new one.
    pub(crate) fn key_for(&self, name: &str) -> String {
        if name.trim().is_empty() {
            return String::new();
        }
        self.0
            .iter()
            .find(|g| same_name(&g.title(), name))
            .map_or_else(|| name.trim().to_owned(), |g| g.key().to_owned())
    }

    /// Whether a group other than the one at `except` is called `name`.
    pub(crate) fn taken(&self, name: &str, except: Option<&str>) -> bool {
        self.0
            .iter()
            .any(|g| Some(g.key()) != except && same_name(&g.title(), name))
    }

    /// Each group's key and what it is called, in order.
    pub(crate) fn choices(&self) -> Vec<(String, String)> {
        self.0
            .iter()
            .map(|g| (g.key().to_owned(), g.title()))
            .collect()
    }

    /// The palette's color fewest groups have.
    pub(crate) fn next_color(&self) -> String {
        let uses = |color: &str| self.0.iter().filter(|g| g.color == color).count();
        PALETTE
            .into_iter()
            .min_by_key(|color| uses(color))
            .unwrap_or(PALETTE[0])
            .to_owned()
    }

    pub(crate) fn add(&mut self, name: &str) {
        let color = self.next_color();
        self.0.push(Group {
            name: name.trim().to_owned(),
            color,
            ..Group::default()
        });
    }

    pub(crate) fn insert(&mut self, at: usize, group: Group) {
        self.0.insert(at.min(self.0.len()), group);
    }

    /// Take a group away. The default group stays.
    pub(crate) fn remove(&mut self, key: &str) -> Option<(usize, Group)> {
        let at = self.position(key).filter(|&at| !self.0[at].is_default)?;
        Some((at, self.0.remove(at)))
    }

    pub(crate) fn get_mut(&mut self, key: &str) -> Option<&mut Group> {
        self.0.iter_mut().find(|g| g.key() == key)
    }

    /// Move a group into the gap before the one at `gap`, or past the last.
    /// False when that is where it is.
    pub(crate) fn move_to_gap(&mut self, key: &str, gap: usize) -> bool {
        let Some(from) = self.position(key) else {
            return false;
        };
        if gap > self.0.len() || gap == from || gap == from + 1 {
            return false;
        }
        let group = self.0.remove(from);
        self.0.insert(if gap > from { gap - 1 } else { gap }, group);
        true
    }

    /// Make the groups and the connections agree: a default group, a group
    /// for every name a connection has, and each connection's spelled as
    /// its group is. True when the groups changed.
    pub(crate) fn reconcile(&mut self, connections: &mut [Connection]) -> bool {
        let before = self.0.clone();
        let mut seen_default = false;
        // By hand, a file can name a group twice or not at all.
        let mut kept: Vec<Group> = Vec::with_capacity(self.0.len() + 1);
        for group in std::mem::take(&mut self.0) {
            let repeated = if group.is_default {
                std::mem::replace(&mut seen_default, true)
            } else {
                group.name.trim().is_empty()
                    || kept.iter().any(|k| same_name(&k.title(), &group.name))
            };
            if !repeated {
                kept.push(group);
            }
        }
        self.0 = kept;
        if !seen_default {
            let color = self.next_color();
            self.0.insert(
                0,
                Group {
                    is_default: true,
                    color,
                    ..Group::default()
                },
            );
        }
        let mut missing: Vec<&str> = Vec::new();
        for conn in connections.iter() {
            let name = conn.group.trim();
            if !name.is_empty()
                && !self.taken(name, None)
                && !missing.iter().any(|m| same_name(m, name))
            {
                missing.push(name);
            }
        }
        // Several at once come in the order the sidebar used to have.
        missing.sort_by_key(|name| name.to_lowercase());
        for name in missing {
            self.add(name);
        }
        for conn in connections {
            let key = self.key_for(&conn.group);
            if conn.group != key {
                conn.group = key;
            }
        }
        self.0 != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn(group: &str) -> Connection {
        Connection {
            group: group.into(),
            ..Connection::default()
        }
    }

    fn keys(groups: &Groups) -> Vec<&str> {
        groups.iter().map(Group::key).collect()
    }

    #[test]
    fn a_new_install_has_the_default_group() {
        let mut groups = Groups::default();
        assert!(groups.reconcile(&mut []));
        assert_eq!(keys(&groups), [""]);
        assert!(groups.get("").unwrap().is_default);
        // Once there, nothing more to do.
        assert!(!groups.reconcile(&mut []));
    }

    #[test]
    fn groups_come_from_the_connections_of_an_older_version() {
        let mut groups = Groups::default();
        let mut connections = [conn("Lab"), conn("home"), conn("lab "), conn("")];
        assert!(groups.reconcile(&mut connections));
        assert_eq!(keys(&groups), ["", "home", "Lab"]);
        let of: Vec<&str> = connections.iter().map(|c| c.group.as_str()).collect();
        assert_eq!(of, ["Lab", "home", "Lab", ""]);
        // Each its own color.
        let colors: std::collections::HashSet<&str> =
            groups.iter().map(|g| g.color.as_str()).collect();
        assert_eq!(colors.len(), 3);
    }

    #[test]
    fn names_match_regardless_of_case() {
        let mut groups = Groups::default();
        groups.reconcile(&mut [conn("Lab")]);
        assert_eq!(groups.key_for(" LAB"), "Lab");
        assert_eq!(groups.key_for("Office "), "Office");
        // The default group by its name on screen, or by none.
        assert_eq!(groups.key_for("default"), "");
        assert_eq!(groups.key_for(" "), "");
        assert!(groups.taken("lab", None) && !groups.taken("lab", Some("Lab")));
        groups.get_mut("").unwrap().name = "Office".into();
        assert_eq!(groups.key_for("office"), "");
        assert!(groups.taken("Office", Some("Lab")));
    }

    #[test]
    fn the_default_group_stays() {
        let mut groups = Groups::default();
        groups.reconcile(&mut [conn("Lab")]);
        assert_eq!(groups.remove(""), None);
        let (at, lab) = groups.remove("Lab").unwrap();
        assert_eq!((at, keys(&groups)), (1, vec![""]));
        groups.insert(at, lab);
        assert_eq!(keys(&groups), ["", "Lab"]);
    }

    #[test]
    fn a_group_moves_into_a_gap() {
        let mut groups = Groups::default();
        groups.reconcile(&mut [conn("A"), conn("B")]);
        assert!(groups.move_to_gap("B", 0));
        assert_eq!(keys(&groups), ["B", "", "A"]);
        assert!(groups.move_to_gap("B", 3));
        assert_eq!(keys(&groups), ["", "A", "B"]);
        // Either side of itself is where it is.
        assert!(!groups.move_to_gap("A", 1) && !groups.move_to_gap("A", 2));
        assert!(!groups.move_to_gap("A", 4) && !groups.move_to_gap("gone", 0));
    }

    #[test]
    fn a_file_edited_by_hand_is_put_right() {
        let named = |name: &str| Group {
            name: name.into(),
            ..Group::default()
        };
        let mut groups = Groups::new(vec![named("Lab"), named("LAB"), named(" ")]);
        assert!(groups.reconcile(&mut []));
        assert_eq!(keys(&groups), ["", "Lab"]);
    }

    #[test]
    fn initials_stand_for_the_name() {
        assert_eq!(initials("Home Lab"), "HL");
        assert_eq!(initials("office"), "OF");
        assert_eq!(initials("dev-fedora box"), "DF");
        assert_eq!(initials("…"), "?");
    }

    #[test]
    fn no_two_circles_read_the_same_while_letters_last() {
        let read = |names: &[&str]| letters(&names.iter().map(|n| (*n).into()).collect::<Vec<_>>());
        assert_eq!(read(&["Default", "Dev", "Home"]), ["DE", "DV", "HO"]);
        assert_eq!(read(&["Home Lab", "Hotel L", "Hl"]), ["HL", "HO", "HL"]);
        assert_eq!(read(&["…", "A", "a"]), ["?", "A", "A"]);
    }
}
