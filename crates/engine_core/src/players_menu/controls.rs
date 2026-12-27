//! One ordered set of actions supplies layout, hit testing and accessible controls.
use super::{Entry, PlayersMenu, Screen};
use crate::{
    localization::Strings,
    players::{EditError, SaveStatus, NAME_CHARACTERS},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Seat,
    Profile,
    New,
    Rename,
    Remove,
    Code,
    Color,
    Play,
    Earlier,
    Base,
    Gear,
    Pose,
    Motion,
    Step,
    Apply,
    Cancel,
    Name,
    Letter,
    Insert,
    Erase,
    Done,
    Confirm,
    Retry,
    Reload,
    Recover,
    Continue,
}

impl Row {
    pub(super) fn cycles(self) -> bool {
        matches!(
            self,
            Self::Seat
                | Self::Profile
                | Self::Color
                | Self::Earlier
                | Self::Base
                | Self::Gear
                | Self::Motion
                | Self::Pose
                | Self::Letter
                | Self::Step
        )
    }
    fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Seat => ("players.seat", "Seat"),
            Self::Profile => ("players.profile", "Player"),
            Self::New => ("players.new", "New player"),
            Self::Rename => ("players.rename", "Rename"),
            Self::Remove => ("players.remove", "Delete player"),
            Self::Code => ("players.code", "Code"),
            Self::Color => ("players.color", "Color"),
            Self::Play => ("players.play", "Play"),
            Self::Earlier => ("players.earlier", "Use an earlier player"),
            Self::Base => ("players.look", "Look"),
            Self::Gear => ("players.gear", "Gear"),
            Self::Pose => ("players.pose", "Pose"),
            Self::Motion => ("players.motion", "Animate"),
            Self::Step => ("players.step", "Step pose"),
            Self::Apply => ("players.apply", "Apply"),
            Self::Cancel => ("players.cancel", "Cancel"),
            Self::Name => ("players.name", "Name"),
            Self::Letter => ("players.letter", "Letter"),
            Self::Insert => ("players.insert", "Add letter"),
            Self::Erase => ("players.erase", "Erase"),
            Self::Done => ("players.done", "Use name"),
            Self::Confirm => ("players.confirm", "Confirm"),
            Self::Retry => ("players.retry", "Retry save"),
            Self::Reload => ("players.reload", "Reload players"),
            Self::Recover => ("players.recover", "Back up and replace"),
            Self::Continue => ("players.continue", "Continue"),
        }
    }

    fn text(self, strings: &Strings) -> &str {
        let (key, label) = self.label();
        strings.tr_or(key, label)
    }
}

impl PlayersMenu {
    pub(super) fn rows(&self) -> Vec<Row> {
        let Some(draft) = &self.draft else {
            return vec![];
        };
        match self.screen {
            Screen::Saving => return vec![],
            Screen::Notice if self.has_codes && self.status == SaveStatus::Retry => {
                return vec![Row::Retry, Row::Continue]
            }
            Screen::Notice => return vec![Row::Continue],
            Screen::Name(_) | Screen::Code => {
                return vec![
                    Row::Name,
                    Row::Letter,
                    Row::Insert,
                    Row::Erase,
                    Row::Done,
                    Row::Cancel,
                ]
            }
            Screen::Confirm(_) => return vec![Row::Cancel, Row::Confirm],
            Screen::Main if matches!(self.entry, Entry::FirstPlay(_)) => {
                return self.first_play_rows(draft)
            }
            Screen::Main => {}
        }
        let mut rows = Vec::new();
        if self.local == [true, true] {
            rows.push(Row::Seat);
        }
        if matches!(self.entry, Entry::Title) {
            rows.push(Row::Profile);
            if !self.roster.is_site() {
                rows.push(Row::New);
            }
            if draft.selected(self.seat).is_some() && !self.roster.is_site() {
                rows.extend([Row::Rename, Row::Remove]);
            }
        }
        if self.has_codes && draft.selected(self.seat).is_some() {
            rows.extend([Row::Code, Row::Color]);
        }
        rows.extend([Row::Base, Row::Gear, Row::Pose, Row::Motion]);
        if !self.motion {
            rows.push(Row::Step);
        }
        rows.extend([Row::Apply, Row::Cancel]);
        if draft == self.players() {
            if self.status == SaveStatus::Retry {
                rows.push(Row::Retry);
            }
            if matches!(self.entry, Entry::Title) && !self.roster.is_site() {
                if self.status == SaveStatus::Damaged {
                    rows.push(Row::Recover);
                }
                if !matches!(self.status, SaveStatus::Ready | SaveStatus::Saved) {
                    rows.push(Row::Reload);
                }
            }
        }
        rows
    }

    pub(super) fn identity(&self, strings: &Strings) -> String {
        let seat = self.seat_label();
        let player = self
            .draft
            .as_ref()
            .and_then(|draft| draft.selected(self.seat));
        let name = player
            .map(|profile| {
                let is_only_one = self
                    .draft
                    .iter()
                    .flat_map(|draft| draft.profiles())
                    .all(|other| other.id() == profile.id() || other.name() != profile.name());
                if self.has_codes && is_only_one {
                    profile.name().to_owned()
                } else {
                    profile.label()
                }
            })
            .unwrap_or_else(|| strings.tr_or("players.guest", "Guest").into());
        format!("{seat}  {name}")
    }

    pub(super) fn labels(&self, strings: &Strings) -> Vec<String> {
        let Some(draft) = &self.draft else {
            return vec![];
        };
        let (base, gear) = self.catalog.indices(self.catalog.look(draft, self.seat));
        let base = &self.catalog.bases[base];
        self.rows()
            .into_iter()
            .map(|row| {
                let label = row.text(strings);
                let value = match row {
                    Row::Seat => return format!("{label}   {}", self.seat_label()),
                    Row::Rename if matches!(self.entry, Entry::FirstPlay(_)) => {
                        let name = draft
                            .selected(self.seat)
                            .map_or("", |profile| profile.name());
                        return format!("{}   {name}", Row::Name.text(strings));
                    }
                    Row::Code => draft
                        .selected(self.seat)
                        .and_then(|profile| profile.code())
                        .map_or("-", |code| code.as_str()),
                    Row::Color => self.color_name(draft, strings),
                    Row::Earlier => match self.earlier_name() {
                        Some(name) => name,
                        None => return label.to_owned(),
                    },
                    Row::Done if self.screen == Screen::Code => {
                        return strings.tr_or("players.useCode", "Use code").to_owned()
                    }
                    Row::Profile if self.fresh.is_some() => {
                        return strings
                            .tr_or("players.useSaved", "Use a saved player")
                            .to_owned()
                    }
                    Row::Profile => return self.identity(strings),
                    Row::New => {
                        return format!(
                            "{label}   {}/{}",
                            draft.profiles().len(),
                            crate::players::PROFILE_LIMIT
                        )
                    }
                    Row::Base => base.choice.text(strings),
                    Row::Gear => gear
                        .checked_sub(1)
                        .map(|index| base.gear[index].text(strings))
                        .unwrap_or_else(|| strings.tr_or("players.bare", "None")),
                    Row::Pose => self.catalog.poses[self.pose].text(strings),
                    Row::Motion => {
                        if self.motion {
                            strings.tr_or("players.on", "On")
                        } else {
                            strings.tr_or("players.off", "Off")
                        }
                    }
                    Row::Name if self.screen == Screen::Code => {
                        return format!("{}   {}_", Row::Code.text(strings), self.name)
                    }
                    Row::Name => return format!("{label}   {}_", self.name),
                    Row::Letter => {
                        let letter = NAME_CHARACTERS.chars().nth(self.character).unwrap_or(' ');
                        let shown = if letter == ' ' {
                            strings.tr_or("players.space", "Space").to_string()
                        } else {
                            letter.to_string()
                        };
                        return format!("{label}   {shown}");
                    }
                    _ => return label.to_owned(),
                };
                format!("{label}   {value}")
            })
            .collect()
    }

    pub(super) fn message(&self, strings: &Strings, touch: bool) -> String {
        if let Some(error) = self.error {
            return match error {
                EditError::Name => strings.tr_or(
                    "players.invalid",
                    "Use 1–16 letters, digits, spaces, ' or -",
                ),
                EditError::Code => {
                    strings.tr_or("players.invalidCode", "Use 1–3 letters, digits, ' or -")
                }
                EditError::SharedCode => strings.tr_or(
                    "players.sharedCode",
                    "Both players have this code. Change one.",
                ),
                EditError::Outfit => {
                    strings.tr_or("players.invalidOutfit", "This outfit is unavailable.")
                }
                EditError::Full => strings.tr_or(
                    "players.full",
                    "Roster full. Play as Guest or pick a player to delete.",
                ),
                _ => strings.tr_or("players.failed", "Cannot use this change. Reopen Players."),
            }
            .into();
        }
        if self.screen == Screen::Confirm(Row::Reload) {
            return strings
                .tr_or("players.discard", "Discard session edits and reload?")
                .into();
        }
        if let Screen::Confirm(action) = self.screen {
            return format!("{}?", action.text(strings));
        }
        if matches!(self.screen, Screen::Name(_)) {
            return strings
                .tr_or("players.type", "Type a name or choose a letter and add it.")
                .into();
        }
        if self.screen == Screen::Code {
            return strings
                .tr_or(
                    "players.typeCode",
                    "1–3 characters. Everyone who plays with you sees it.",
                )
                .into();
        }
        match self.status {
            SaveStatus::Saving => {
                strings.tr_or("players.saving", "Saving… Wait for Saved before leaving.")
            }
            SaveStatus::Unavailable => {
                strings.tr_or("players.unavailable", "Session only. Storage unavailable.")
            }
            SaveStatus::Unsupported => strings.tr_or(
                "players.unsupported",
                "Session only. Different save version.",
            ),
            SaveStatus::Damaged => {
                strings.tr_or("players.damaged", "Session only. Damaged save preserved.")
            }
            SaveStatus::BackupsFull => {
                strings.tr_or("players.backups", "Session only. Backup slots are full.")
            }
            SaveStatus::Conflict => strings.tr_or(
                "players.conflict",
                "Session only. Another window changed this save.",
            ),
            SaveStatus::Retry => strings.tr_or(
                "players.retryHint",
                "Session only. Save failed. Retry when ready.",
            ),
            _ if self.catalog.missing && self.screen != Screen::Notice => {
                strings.tr_or("players.missing", "Some outfits are unavailable.")
            }
            SaveStatus::Saved if self.screen == Screen::Notice => {
                strings.tr_or("players.saved", "Saved")
            }
            SaveStatus::Saved | SaveStatus::Ready if touch => {
                strings.tr_or("players.touch", "Tap to choose. Menu cancels.")
            }
            SaveStatus::Saved | SaveStatus::Ready if self.gamepad_hint => strings.tr_or(
                "players.gamepad",
                "D-pad to choose   •   A to select   •   B to cancel",
            ),
            SaveStatus::Saved | SaveStatus::Ready => strings.tr_or(
                "players.hint",
                "Arrows to choose   •   Enter to select   •   Esc to cancel",
            ),
        }
        .into()
    }
}
