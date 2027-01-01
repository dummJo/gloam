// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Data model and local file storage for companion notes, checklist and links.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Error;

/// Maximum number of characters allowed in [`Book::notes`].
pub const NOTES_MAX: usize = 20_000;

/// Maximum number of characters allowed in one checklist item.
pub const ITEM_MAX: usize = 200;

/// Maximum number of checklist items allowed in a [`Book`].
pub const ITEMS_MAX: usize = 100;

/// Maximum number of characters allowed in a reference title.
pub const TITLE_MAX: usize = 100;

/// Maximum number of characters allowed in a reference link.
pub const LINK_MAX: usize = 2048;

/// Maximum number of references allowed in a [`Book`].
pub const REFS_MAX: usize = 100;

/// Player-written companion book stored in `companion.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    /// Free-form notes written by the player.
    pub notes: String,
    /// Player-managed checklist items.
    pub checklist: Vec<Item>,
    /// Player-managed reference links.
    pub references: Vec<Reference>,
}

/// One checklist entry written by the player.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    /// Text of the checklist item.
    pub text: String,
    /// Whether the item is checked off.
    pub done: bool,
}

/// One reference link saved by the player.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reference {
    /// Label shown for the link.
    pub title: String,
    /// Destination URL copied on request.
    pub link: String,
}

/// Validation problem when editing a [`Book`].
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    /// The supplied text was empty after trimming.
    #[error("Nothing was typed.")]
    Empty,
    /// The supplied text exceeded its character limit.
    #[error("That is too long.")]
    TooLong,
    /// The list has reached its maximum size.
    #[error("The list is full.")]
    Full,
    /// The supplied link is not a valid `http://` or `https://` URL.
    #[error("A link must start with http:// or https:// and have no spaces.")]
    Link,
    /// The requested entry index is out of range.
    #[error("That entry does not exist.")]
    Missing,
}

impl Book {
    /// Replace the notes text if it does not exceed [`NOTES_MAX`] characters.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::TooLong`] when `text` has more than [`NOTES_MAX`] characters.
    pub fn set_notes(&mut self, text: &str) -> Result<(), Problem> {
        if text.chars().count() > NOTES_MAX {
            return Err(Problem::TooLong);
        }
        text.clone_into(&mut self.notes);
        Ok(())
    }

    /// Add a trimmed checklist item to the end of [`Self::checklist`].
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Empty`] when empty after trimming, [`Problem::TooLong`] when longer
    /// than [`ITEM_MAX`] characters, or [`Problem::Full`] when [`ITEMS_MAX`] items exist.
    pub fn add_item(&mut self, text: &str) -> Result<(), Problem> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(Problem::Empty);
        }
        if trimmed.chars().count() > ITEM_MAX {
            return Err(Problem::TooLong);
        }
        if self.checklist.len() >= ITEMS_MAX {
            return Err(Problem::Full);
        }
        self.checklist.push(Item {
            text: trimmed.to_owned(),
            done: false,
        });
        Ok(())
    }

    /// Flip the done state of the checklist item at `index`.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Missing`] when `index` is out of range.
    pub fn toggle(&mut self, index: usize) -> Result<(), Problem> {
        let item = self.checklist.get_mut(index).ok_or(Problem::Missing)?;
        item.done = !item.done;
        Ok(())
    }

    /// Remove the checklist item at `index`.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Missing`] when `index` is out of range.
    pub fn remove_item(&mut self, index: usize) -> Result<(), Problem> {
        if index >= self.checklist.len() {
            return Err(Problem::Missing);
        }
        self.checklist.remove(index);
        Ok(())
    }

    /// Swap the checklist item at `index` with its neighbour above (`up == true`) or below.
    /// Moving the first item up or the last item down succeeds without changing anything.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Missing`] when `index` is out of range.
    pub fn move_item(&mut self, index: usize, up: bool) -> Result<(), Problem> {
        if index >= self.checklist.len() {
            return Err(Problem::Missing);
        }
        if up {
            if index > 0 {
                self.checklist.swap(index - 1, index);
            }
        } else if index + 1 < self.checklist.len() {
            self.checklist.swap(index, index + 1);
        }
        Ok(())
    }

    /// Add a reference link with an optional title to [`Self::references`].
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Empty`] for an empty link, [`Problem::Link`] for an invalid or overly
    /// long link, [`Problem::TooLong`] when `title` exceeds [`TITLE_MAX`] characters, or
    /// [`Problem::Full`] when [`REFS_MAX`] references exist.
    pub fn add_reference(&mut self, title: &str, link: &str) -> Result<(), Problem> {
        let link = validate_link(link)?;
        let title = title.trim();
        if title.chars().count() > TITLE_MAX {
            return Err(Problem::TooLong);
        }
        if self.references.len() >= REFS_MAX {
            return Err(Problem::Full);
        }
        let title = if title.is_empty() {
            link.chars().take(TITLE_MAX).collect()
        } else {
            title.to_owned()
        };
        self.references.push(Reference {
            title,
            link: link.to_owned(),
        });
        Ok(())
    }

    /// Remove the reference at `index`.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Missing`] when `index` is out of range.
    pub fn remove_reference(&mut self, index: usize) -> Result<(), Problem> {
        if index >= self.references.len() {
            return Err(Problem::Missing);
        }
        self.references.remove(index);
        Ok(())
    }

    /// Load a book from `path`. A missing file produces an empty [`Book`].
    /// Never modifies the file on disk.
    ///
    /// # Errors
    ///
    /// Returns [`Error::File`] if the file cannot be read, contains invalid TOML, or violates
    /// any [`Book`] limit.
    pub fn load(path: &Path) -> Result<Self, Error> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(Error::file(path, &e)),
        };
        let book: Self = toml::from_str(&text).map_err(|e| Error::file(path, &e))?;
        book.validate(path)?;
        Ok(book)
    }

    /// Save the book to `path` via a sibling `.tmp` file renamed over the target.
    ///
    /// # Errors
    ///
    /// Returns [`Error::File`] if the parent folder is missing or writing fails.
    pub fn save(&self, path: &Path) -> Result<(), Error> {
        self.validate(path)?;
        let text = toml::to_string(self).map_err(|e| Error::file(path, &e))?;
        let tmp = tmp_path(path)?;
        if let Err(e) = fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, path)) {
            let _ = fs::remove_file(&tmp);
            return Err(Error::file(path, &e));
        }
        Ok(())
    }

    /// Save only if the on-disk book still matches the last loaded version.
    /// The sibling lock serializes this check and write across Companion windows.
    ///
    /// # Errors
    /// Returns an error without replacing the book if it changed or is locked.
    pub fn save_if_unchanged(&self, path: &Path, expected: &Self) -> Result<(), Error> {
        let name = path
            .file_name()
            .ok_or_else(|| Error::file(path, "path has no file name"))?;
        let mut lock_name = name.to_os_string();
        lock_name.push(".lock");
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.with_file_name(lock_name))
            .map_err(|e| Error::file(path, &e))?;
        lock.try_lock().map_err(|e| Error::file(path, &e))?;
        if &Self::load(path)? != expected {
            return Err(Error::file(
                path,
                "another window changed the saved book. Copy your edits before reopening",
            ));
        }
        self.save(path)
    }

    fn validate(&self, path: &Path) -> Result<(), Error> {
        if self.notes.chars().count() > NOTES_MAX {
            return Err(Error::file(
                path,
                &format!("notes exceed the {NOTES_MAX} character limit"),
            ));
        }
        if self.checklist.len() > ITEMS_MAX {
            return Err(Error::file(
                path,
                &format!("checklist exceeds the {ITEMS_MAX} item limit"),
            ));
        }
        for (index, item) in self.checklist.iter().enumerate() {
            if item.text.chars().count() > ITEM_MAX {
                return Err(Error::file(
                    path,
                    &format!(
                        "checklist item {} exceeds the {ITEM_MAX} character limit",
                        index + 1
                    ),
                ));
            }
        }
        if self.references.len() > REFS_MAX {
            return Err(Error::file(
                path,
                &format!("references exceed the {REFS_MAX} link limit"),
            ));
        }
        for (index, reference) in self.references.iter().enumerate() {
            if reference.title.chars().count() > TITLE_MAX {
                return Err(Error::file(
                    path,
                    &format!(
                        "reference {} title exceeds the {TITLE_MAX} character limit",
                        index + 1
                    ),
                ));
            }
            if reference.link.chars().count() > LINK_MAX {
                return Err(Error::file(
                    path,
                    &format!(
                        "reference {} link exceeds the {LINK_MAX} character limit",
                        index + 1
                    ),
                ));
            }
        }
        Ok(())
    }
}

fn validate_link(raw: &str) -> Result<&str, Problem> {
    let link = raw.trim();
    if link.is_empty() {
        return Err(Problem::Empty);
    }
    if link.chars().count() > LINK_MAX {
        return Err(Problem::Link);
    }
    if link.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Problem::Link);
    }
    let Some((scheme, rest)) = link.split_once("://") else {
        return Err(Problem::Link);
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err(Problem::Link);
    }
    if rest.split(['/', '?', '#']).next().is_none_or(str::is_empty) {
        return Err(Problem::Link);
    }
    Ok(link)
}

fn tmp_path(path: &Path) -> Result<PathBuf, Error> {
    let Some(name) = path.file_name() else {
        return Err(Error::file(path, "path has no file name"));
    };
    let mut tmp = name.to_os_string();
    tmp.push(".tmp");
    Ok(path.with_file_name(tmp))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn new_book_is_empty_and_missing_file_loads_empty() {
        let book = Book::default();
        assert_eq!(book.notes, "");
        assert_eq!(book.checklist, []);
        assert_eq!(book.references, []);

        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("companion.toml");
        let loaded = Book::load(&missing).unwrap();
        assert_eq!(loaded, Book::default());
        assert!(!missing.exists());
    }

    #[test]
    fn set_notes_stores_text_and_enforces_character_limit() {
        let mut book = Book::default();
        assert_eq!(book.set_notes("  keep spaces \nline 2  "), Ok(()));
        assert_eq!(book.notes, "  keep spaces \nline 2  ");

        let exact = "é".repeat(NOTES_MAX);
        assert_eq!(book.set_notes(&exact), Ok(()));
        assert_eq!(book.notes, exact);

        let too_long = "é".repeat(NOTES_MAX + 1);
        assert_eq!(book.set_notes(&too_long), Err(Problem::TooLong));
        assert_eq!(book.notes, exact);
    }

    #[test]
    fn add_item_trims_and_enforces_empty_length_and_capacity() {
        let mut book = Book::default();
        assert_eq!(book.add_item(""), Err(Problem::Empty));
        assert_eq!(book.add_item("   \t\n  "), Err(Problem::Empty));
        assert_eq!(book.checklist, []);

        assert_eq!(book.add_item("  roll on round 7  "), Ok(()));
        assert_eq!(
            book.checklist,
            vec![Item {
                text: "roll on round 7".into(),
                done: false,
            }]
        );

        let exact = "a".repeat(ITEM_MAX);
        assert_eq!(book.add_item(&format!("  {exact}  ")), Ok(()));
        assert_eq!(book.checklist[1].text, exact);

        let too_long = "a".repeat(ITEM_MAX + 1);
        assert_eq!(book.add_item(&too_long), Err(Problem::TooLong));

        for _ in book.checklist.len()..ITEMS_MAX {
            assert_eq!(book.add_item("step"), Ok(()));
        }
        assert_eq!(book.checklist.len(), ITEMS_MAX);
        assert_eq!(book.add_item("one too many"), Err(Problem::Full));
        assert_eq!(book.checklist.len(), ITEMS_MAX);
    }

    #[test]
    fn toggle_flips_done_and_rejects_out_of_range() {
        let mut book = Book {
            notes: String::new(),
            checklist: vec![Item {
                text: "scout lobby".into(),
                done: false,
            }],
            references: Vec::new(),
        };

        assert_eq!(book.toggle(0), Ok(()));
        assert!(book.checklist[0].done);
        assert_eq!(book.toggle(0), Ok(()));
        assert!(!book.checklist[0].done);
        assert_eq!(book.toggle(1), Err(Problem::Missing));
    }

    #[test]
    fn remove_item_deletes_entry_and_rejects_out_of_range() {
        let mut book = Book {
            notes: String::new(),
            checklist: vec![
                Item {
                    text: "first".into(),
                    done: false,
                },
                Item {
                    text: "second".into(),
                    done: true,
                },
            ],
            references: Vec::new(),
        };

        assert_eq!(book.remove_item(2), Err(Problem::Missing));
        assert_eq!(book.remove_item(0), Ok(()));
        assert_eq!(
            book.checklist,
            vec![Item {
                text: "second".into(),
                done: true,
            }]
        );
        assert_eq!(book.remove_item(1), Err(Problem::Missing));
    }

    #[test]
    fn move_item_swaps_neighbours_and_handles_edges_without_panic() {
        fn names(b: &Book) -> Vec<&str> {
            b.checklist.iter().map(|i| i.text.as_str()).collect()
        }

        let mut empty = Book::default();
        assert_eq!(empty.move_item(0, true), Err(Problem::Missing));
        assert_eq!(empty.move_item(0, false), Err(Problem::Missing));

        let mut book = Book {
            notes: String::new(),
            checklist: vec![
                Item {
                    text: "a".into(),
                    done: false,
                },
                Item {
                    text: "b".into(),
                    done: false,
                },
                Item {
                    text: "c".into(),
                    done: false,
                },
            ],
            references: Vec::new(),
        };

        assert_eq!(book.move_item(0, true), Ok(()));
        assert_eq!(names(&book), vec!["a", "b", "c"]);

        assert_eq!(book.move_item(2, false), Ok(()));
        assert_eq!(names(&book), vec!["a", "b", "c"]);

        assert_eq!(book.move_item(1, true), Ok(()));
        assert_eq!(names(&book), vec!["b", "a", "c"]);

        assert_eq!(book.move_item(1, false), Ok(()));
        assert_eq!(names(&book), vec!["b", "c", "a"]);

        assert_eq!(book.move_item(3, true), Err(Problem::Missing));
        assert_eq!(book.move_item(3, false), Err(Problem::Missing));
    }

    #[test]
    fn add_reference_accepts_valid_http_and_https_and_defaults_empty_title() {
        let mut book = Book::default();
        assert_eq!(
            book.add_reference("  Guide  ", "  https://example.org/a  "),
            Ok(())
        );
        assert_eq!(book.add_reference("", "http://example.org"), Ok(()));
        assert_eq!(book.add_reference("   ", "HTTPS://Example.org/x"), Ok(()));

        assert_eq!(
            book.references,
            vec![
                Reference {
                    title: "Guide".into(),
                    link: "https://example.org/a".into(),
                },
                Reference {
                    title: "http://example.org".into(),
                    link: "http://example.org".into(),
                },
                Reference {
                    title: "HTTPS://Example.org/x".into(),
                    link: "HTTPS://Example.org/x".into(),
                },
            ]
        );
    }

    #[test]
    fn add_reference_rejects_bad_links_and_enforces_limits() {
        let mut book = Book::default();
        assert_eq!(book.add_reference("Empty", ""), Err(Problem::Empty));
        assert_eq!(book.add_reference("Spaces", "   "), Err(Problem::Empty));

        for bad in [
            "javascript:alert(1)",
            "file:///C:/x",
            "ftp://example.org",
            "data:text/plain;base64,AAAA",
            "https://",
            "https://exa mple.org",
            "https://example.org/a b",
            "https://example.org/a\nb",
            "https://example.org/a\x07b",
        ] {
            assert_eq!(
                book.add_reference("Bad", bad),
                Err(Problem::Link),
                "expected Problem::Link for `{bad}`"
            );
        }

        let prefix = "https://example.org/";
        let too_long_link = format!("{prefix}{}", "a".repeat(LINK_MAX + 1 - prefix.len()));
        assert_eq!(
            book.add_reference("Long", &too_long_link),
            Err(Problem::Link)
        );

        let too_long_title = "t".repeat(TITLE_MAX + 1);
        assert_eq!(
            book.add_reference(&too_long_title, "https://example.org"),
            Err(Problem::TooLong)
        );
        assert_eq!(book.references, []);

        let exact_title = "t".repeat(TITLE_MAX);
        assert_eq!(
            book.add_reference(&exact_title, "https://example.org/ok"),
            Ok(())
        );
        for _ in book.references.len()..REFS_MAX {
            assert_eq!(book.add_reference("Ref", "https://example.org"), Ok(()));
        }
        assert_eq!(
            book.add_reference("Extra", "https://example.org/extra"),
            Err(Problem::Full)
        );
        assert_eq!(book.references.len(), REFS_MAX);
    }

    #[test]
    fn remove_reference_deletes_entry_and_rejects_out_of_range() {
        let mut book = Book {
            notes: String::new(),
            checklist: Vec::new(),
            references: vec![
                Reference {
                    title: "One".into(),
                    link: "https://example.org/1".into(),
                },
                Reference {
                    title: "Two".into(),
                    link: "https://example.org/2".into(),
                },
            ],
        };

        assert_eq!(book.remove_reference(2), Err(Problem::Missing));
        assert_eq!(book.remove_reference(0), Ok(()));
        assert_eq!(
            book.references,
            vec![Reference {
                title: "Two".into(),
                link: "https://example.org/2".into(),
            }]
        );
        assert_eq!(book.remove_reference(1), Err(Problem::Missing));
    }

    #[test]
    fn save_and_load_round_trip_without_leaving_tmp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let original = Book {
            notes: "Remember level timings.".into(),
            checklist: vec![
                Item {
                    text: "Check positioning".into(),
                    done: false,
                },
                Item {
                    text: "Save interest".into(),
                    done: true,
                },
            ],
            references: vec![Reference {
                title: "Wiki".into(),
                link: "https://example.org/wiki".into(),
            }],
        };

        original.save(&path).unwrap();
        assert!(path.is_file());

        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["companion.toml"]);

        let loaded = Book::load(&path).unwrap();
        assert_eq!(loaded, original);
    }

    #[test]
    fn save_into_missing_folder_returns_err() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("does-not-exist").join("companion.toml");
        let book = Book::default();
        assert!(book.save(&path).is_err());
    }

    #[test]
    fn load_broken_toml_returns_err_and_leaves_file_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let broken = b"notes = [";
        fs::write(&path, broken).unwrap();

        assert!(Book::load(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), broken);
    }

    #[test]
    fn load_over_limit_checklist_returns_err_and_leaves_file_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("companion.toml");
        let checklist = (0..=ITEMS_MAX)
            .map(|i| Item {
                text: format!("item {i}"),
                done: false,
            })
            .collect();
        let oversized = Book {
            notes: String::new(),
            checklist,
            references: Vec::new(),
        };
        let raw = toml::to_string(&oversized).unwrap();
        fs::write(&path, &raw).unwrap();

        assert!(Book::load(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    }
}
