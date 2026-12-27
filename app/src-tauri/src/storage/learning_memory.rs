use super::{open, sensitive_word};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

// Only promote repeated spelling variants surrounded by the same words.
// Homophones are allowed here precisely because the rule is phrase-specific.
fn sound_key(word: &str) -> String {
    word.replace("que", "ke")
        .replace("qui", "ki")
        .replace("ce", "se")
        .replace("ci", "si")
        .replace("ll", "y")
        .replace('v', "b")
        .replace('z', "s")
        .replace('h', "")
        .replace('c', "k")
}

pub(super) fn contextual_edit(before: &str, after: &str) -> bool {
    let left: Vec<_> = before.split_whitespace().collect();
    let right: Vec<_> = after.split_whitespace().collect();
    if !(3..=5).contains(&left.len())
        || left.len() != right.len()
        || left.first() != right.first()
        || left.last() != right.last()
    {
        return false;
    }
    let mut changes = left.iter().zip(&right).filter(|(a, b)| a != b);
    let Some((a, b)) = changes.next() else {
        return false;
    };
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    changes.next().is_none()
        && a != b
        && [&a, &b].iter().all(|word| {
            word.chars().count() >= 4
                && word.chars().all(char::is_alphabetic)
                && !sensitive_word(word)
        })
        && sound_key(&a) == sound_key(&b)
}

pub(super) fn prepare(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS learning_actions(
         id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL,
         term TEXT NOT NULL COLLATE NOCASE, replacement TEXT NOT NULL,
         UNIQUE(kind,term));",
    )
}

pub(super) fn remember(
    db: &Connection,
    kind: &str,
    term: &str,
    replacement: &str,
) -> rusqlite::Result<()> {
    #[cfg(test)]
    prepare(db)?;
    // A new ID invalidates old notifications for the same correction.
    db.execute(
        "INSERT OR REPLACE INTO learning_actions(kind,term,replacement) VALUES(?1,?2,?3)",
        params![kind, term, replacement],
    )?;
    db.execute(
        "DELETE FROM learning_actions WHERE id NOT IN
        (SELECT id FROM learning_actions ORDER BY id DESC LIMIT 30)",
        [],
    )?;
    Ok(())
}

#[derive(Serialize)]
pub(crate) struct Action {
    id: i64,
    term: String,
    replacement: String,
    kind: String,
}

fn action(row: &rusqlite::Row<'_>) -> rusqlite::Result<Action> {
    Ok(Action {
        id: row.get(0)?,
        term: row.get(1)?,
        replacement: row.get(2)?,
        kind: row.get(3)?,
    })
}

#[tauri::command]
pub(crate) fn learning_recent(app: AppHandle) -> Result<Vec<Action>, String> {
    let db = open(&app)?;
    let mut statement = db.prepare(
        "SELECT a.id,a.term,a.replacement,a.kind FROM learning_actions a
         JOIN dictionary_meta m ON m.term=CASE WHEN a.kind='alias' THEN a.replacement ELSE a.term END
         WHERE m.enabled=1 AND (
           (a.kind='alias' AND EXISTS(SELECT 1 FROM learned_aliases l
               WHERE l.term=a.term AND l.replacement=a.replacement))
           OR (a.kind=m.source AND EXISTS(SELECT 1 FROM dictionary d
               WHERE d.term=a.term AND d.replacement=a.replacement)))
         ORDER BY a.id DESC"
    ).map_err(|e|e.to_string())?;
    let rows = statement.query_map([], action).map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

fn remove_alias(db: &Connection, item: &Action) -> rusqlite::Result<usize> {
    let removed = db.execute(
        "DELETE FROM learned_aliases WHERE term=?1 AND replacement=?2",
        params![item.term, item.replacement],
    )?;
    if removed == 0 {
        return Ok(0);
    }
    // Never remove a term saved manually or still used by another pronunciation.
    let orphan = db.execute(
        "DELETE FROM dictionary_meta WHERE term=?1 AND source='learned'
         AND NOT EXISTS(SELECT 1 FROM learned_aliases WHERE replacement=?1 COLLATE NOCASE)
         AND EXISTS(SELECT 1 FROM dictionary WHERE term=?1 AND replacement=?1)",
        [&item.replacement],
    )?;
    if orphan == 1 {
        db.execute("DELETE FROM dictionary WHERE term=?1", [&item.replacement])?;
        db.execute(
            "DELETE FROM auto_learned_words WHERE term=?1",
            [&item.replacement],
        )?;
    }
    Ok(removed)
}

fn remove_phrase(db: &Connection, item: &Action) -> rusqlite::Result<usize> {
    let removed = db.execute(
        "DELETE FROM dictionary WHERE term=?1 AND replacement=?2
         AND EXISTS(SELECT 1 FROM dictionary_meta WHERE term=?1 AND source=?3)",
        params![item.term, item.replacement, item.kind],
    )?;
    if removed == 1 {
        db.execute("DELETE FROM dictionary_meta WHERE term=?1", [&item.term])?;
    }
    Ok(removed)
}

pub(super) fn undo(db: &mut Connection, id: i64) -> Result<(), String> {
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let item = tx
        .query_row(
            "SELECT id,term,replacement,kind FROM learning_actions WHERE id=?1",
            [id],
            action,
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Este aprendizaje ya no está disponible.")?;
    let count = match item.kind.as_str() {
        "alias" => remove_alias(&tx, &item),
        "context" | "punctuation" => remove_phrase(&tx, &item),
        _ => Ok(0),
    }
    .map_err(|e| e.to_string())?;
    if count != 1 {
        return Err("La regla cambió. Se conservó la edición actual.".into());
    }
    tx.execute("DELETE FROM learning_actions WHERE id=?1", [id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn learning_undo(app: AppHandle, id: i64) -> Result<(), String> {
    undo(&mut open(&app)?, id)?;
    let _ = app.emit("learning://updated", ());
    Ok(())
}
