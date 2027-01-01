// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Fixed user-visible notices shown in companion mode.

/// Banner shown at the top of the companion window.
pub const BANNER: &str =
    "Companion mode. gloam is not reading your game. Nothing here comes from your match.";

/// Notice shown next to the notes editor.
pub const NOTES_NOTE: &str = "Notes stay on this PC. gloam does not send them anywhere.";

/// Notice shown next to the checklist.
pub const LIST_NOTE: &str = "This list is yours. Items are added only when you choose them.";

/// Notice shown next to the links list.
pub const LINKS_NOTE: &str =
    "Links are only copied when you press Copy. gloam opens nothing and downloads nothing.";

/// All fixed notices shown in companion mode.
pub const ALL: [&str; 4] = [BANNER, NOTES_NOTE, LIST_NOTE, LINKS_NOTE];

pub(crate) const WINDOW_TITLE: &str = "Gloam | Notes & Checklist";
pub(crate) const PIN: &str = "Always on top";
pub(crate) const ZOOM_OUT: &str = "A-";
pub(crate) const ZOOM_IN: &str = "A+";
pub(crate) const SAVED: &str = "Saved.";
pub(crate) const UNSAVED: &str = "Unsaved changes.";
pub(crate) const COPIED: &str = "Copied.";
pub(crate) const SAVE_FAILED_PREFIX: &str = "Could not save: ";
pub(crate) const SAVE_FAILED_SUFFIX: &str = "Your text is still here.";
pub(crate) const NOTES_HEADING: &str = "Notes";
pub(crate) const SAVE_NOTES: &str = "Save notes";
pub(crate) const CLEAR: &str = "Clear";
pub(crate) const CHECKLIST_HEADING: &str = "Checklist";
pub(crate) const UP: &str = "Up";
pub(crate) const DOWN: &str = "Down";
pub(crate) const DELETE: &str = "Delete";
pub(crate) const NEW_ITEM_HINT: &str = "New item";
pub(crate) const ADD_ITEM: &str = "Add item";
pub(crate) const LINKS_HEADING: &str = "Links";
pub(crate) const COPY: &str = "Copy";
pub(crate) const TITLE_HINT: &str = "Title";
pub(crate) const LINK_HINT: &str = "Link";
pub(crate) const ADD_LINK: &str = "Add link";
pub(crate) const DRAFT_PENDING: &str =
    "Add or clear the unfinished item or link before saving. Your text is still here.";
pub(crate) const SAVE_ALL: &str = "Save all changes";
pub(crate) const COPY_WORK: &str = "Copy unsaved work";
pub(crate) const PREPARE: &str = "Prepare";
pub(crate) const REFERENCES: &str = "References";
pub(crate) const BEFORE_QUEUE: &str = "Before you queue";
pub(crate) const PREP_NOTICE: &str =
    "Set one practice objective and use your own notes. This page does not adapt to a match.";
pub(crate) const CHECKLIST_PROGRESS: &str = "Your checklist:";
pub(crate) const PREP_SUGGESTIONS: &str = "Optional preparation checklist";
pub(crate) const ADD_PREP: &str = "Add preparation checklist";
pub(crate) const PREP_ADDED: &str = "Checklist added. Save when ready.";
pub(crate) const PREP_PRESENT: &str = "Preparation items already added.";
pub(crate) const AFTER_MATCH: &str = "After the match";
pub(crate) const REFLECT_NOTICE: &str = "Capture decisions worth repeating and what to practise next. Copy the prompts into your own notes.";
pub(crate) const COPY_REFLECTION: &str = "Copy reflection prompts";
pub(crate) const REFERENCE_NOTICE: &str = "Save official patch notes or your own study links in References. No links are opened automatically.";
pub(crate) const CLOSE_TITLE: &str = "Unsaved companion changes";
pub(crate) const CLOSE_NOTICE: &str = "Keep your notes and checklist before closing?";
pub(crate) const KEEP_EDITING: &str = "Keep editing";
pub(crate) const SAVE_CLOSE: &str = "Save and close";
pub(crate) const DISCARD: &str = "Discard changes";
pub(crate) const HEADING: &str = "Notes & Checklist";
pub(crate) const WORKSPACE: &str = "DUMMVINCI / PERSONAL WORKSPACE";
pub(crate) const PREP_STEPS: [&str; 4] = [
    "Set a practice objective before queueing",
    "Review the current patch notes before queueing",
    "Decide when to stop and take a break",
    "Review the completed match afterward",
];
pub(crate) const REFLECTION: &str = "Completed-match reflection\nPlacement:\nDecision I would repeat:\nDecision I would change:\nOne thing to practise next:";

/// All headings, button labels, input hints and fixed status strings in the companion window.
pub const LABELS: &[&str] = &[
    WINDOW_TITLE,
    PIN,
    ZOOM_OUT,
    ZOOM_IN,
    SAVED,
    UNSAVED,
    COPIED,
    SAVE_FAILED_PREFIX,
    SAVE_FAILED_SUFFIX,
    NOTES_HEADING,
    SAVE_NOTES,
    CLEAR,
    CHECKLIST_HEADING,
    UP,
    DOWN,
    DELETE,
    NEW_ITEM_HINT,
    ADD_ITEM,
    LINKS_HEADING,
    COPY,
    TITLE_HINT,
    LINK_HINT,
    ADD_LINK,
    DRAFT_PENDING,
    SAVE_ALL,
    COPY_WORK,
    PREPARE,
    REFERENCES,
    BEFORE_QUEUE,
    PREP_NOTICE,
    CHECKLIST_PROGRESS,
    PREP_SUGGESTIONS,
    ADD_PREP,
    PREP_ADDED,
    PREP_PRESENT,
    AFTER_MATCH,
    REFLECT_NOTICE,
    COPY_REFLECTION,
    REFERENCE_NOTICE,
    CLOSE_TITLE,
    CLOSE_NOTICE,
    KEEP_EDITING,
    SAVE_CLOSE,
    DISCARD,
    HEADING,
    WORKSPACE,
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::Problem;

    #[test]
    fn constants_match_exact_wording() {
        assert_eq!(
            BANNER,
            "Companion mode. gloam is not reading your game. Nothing here comes from your match."
        );
        assert_eq!(
            NOTES_NOTE,
            "Notes stay on this PC. gloam does not send them anywhere."
        );
        assert_eq!(
            LIST_NOTE,
            "This list is yours. Items are added only when you choose them."
        );
        assert_eq!(
            LINKS_NOTE,
            "Links are only copied when you press Copy. gloam opens nothing and downloads nothing."
        );
        assert_eq!(ALL, [BANNER, NOTES_NOTE, LIST_NOTE, LINKS_NOTE]);
    }

    #[test]
    fn fixed_texts_and_problems_avoid_forbidden_words() {
        let forbidden = ["mmr", "tip", "recommend", "advice"];
        let problems = [
            Problem::Empty,
            Problem::TooLong,
            Problem::Full,
            Problem::Link,
            Problem::Missing,
        ];

        for text in ALL
            .into_iter()
            .chain(LABELS.iter().copied())
            .chain(PREP_STEPS)
            .chain([REFLECTION])
        {
            let lower = text.to_lowercase();
            for word in forbidden {
                assert!(
                    !lower.contains(word),
                    "fixed text `{text}` must not contain `{word}`"
                );
            }
        }

        for problem in problems {
            let shown = problem.to_string();
            let lower = shown.to_lowercase();
            for word in forbidden {
                assert!(
                    !lower.contains(word),
                    "problem text `{shown}` must not contain `{word}`"
                );
            }
        }
    }
}
