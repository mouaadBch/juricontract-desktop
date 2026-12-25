//! The user's clients, saved on this computer. The fields and their rules are the web app's
//! (contralyse-backend/app/clients/schema.py).

use crate::db::{Database, StoreError};
use crate::search::{fold, matches};
use rusqlite::{Connection, Row, named_params};
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClientKind {
    Person,
    Company,
}

/// What the user fills in. An empty field is None.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientFields {
    kind: ClientKind,
    name: String,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
    notes: Option<String>,
    /// Person only.
    cin: Option<String>,
    /// Company only, like the two below: 15 digits.
    ice: Option<String>,
    rc: Option<String>,
    if_number: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    id: i64,
    #[serde(flatten)]
    fields: ClientFields,
    /// UTC, as "2026-12-25T10:30:00Z".
    created_at: String,
}

impl ClientFields {
    /// Trims every field, drops those of the other kind of client, and refuses what is not valid.
    fn checked(self) -> Result<ClientFields, StoreError> {
        let company = self.kind == ClientKind::Company;
        let name = clean(Some(self.name), 255)?.ok_or(StoreError::NameMissing)?;
        let email = clean(self.email, 255)?;
        if email.as_deref().is_some_and(|e| !is_email(e)) {
            return Err(StoreError::EmailInvalid);
        }
        // Often copied with spaces between its groups of digits.
        let ice = (self.ice.filter(|_| company))
            .map(|ice| ice.split_whitespace().collect::<String>())
            .filter(|ice| !ice.is_empty());
        if (ice.as_deref()).is_some_and(|i| i.len() != 15 || !i.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(StoreError::IceInvalid);
        }
        Ok(ClientFields {
            kind: self.kind,
            name,
            email,
            phone: clean(self.phone, 50)?,
            address: clean(self.address, 500)?,
            notes: clean(self.notes, 5000)?,
            cin: clean(self.cin.filter(|_| !company), 20)?.map(|cin| cin.to_uppercase()),
            ice,
            rc: clean(self.rc.filter(|_| company), 50)?,
            if_number: clean(self.if_number.filter(|_| company), 50)?,
        })
    }

    fn matches(&self, query: &str) -> bool {
        let words = [Some(&self.name), self.email.as_ref()];
        let numbers = [&self.phone, &self.cin, &self.ice, &self.rc, &self.if_number];
        let words: Vec<&str> = words.into_iter().flatten().map(String::as_str).collect();
        let numbers: Vec<&str> = numbers.into_iter().flatten().map(String::as_str).collect();
        matches(query, &words, &numbers)
    }
}

/// The value without the spaces around it, None when nothing is left. Refused when too long.
pub fn clean(value: Option<String>, longest: usize) -> Result<Option<String>, StoreError> {
    let value = value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    match value {
        Some(v) if v.chars().count() > longest => Err(StoreError::TooLong),
        value => Ok(value),
    }
}

/// Catches typing mistakes; only sending a message would prove that an address exists.
fn is_email(text: &str) -> bool {
    text.split_once('@').is_some_and(|(user, domain)| {
        !user.is_empty()
            && !text.contains(char::is_whitespace)
            && !domain.contains('@')
            && domain.contains('.')
            && domain.split('.').all(|part| !part.is_empty())
    })
}

fn read(row: &Row) -> rusqlite::Result<Client> {
    let kind: String = row.get("kind")?;
    Ok(Client {
        id: row.get("id")?,
        fields: ClientFields {
            kind: match kind.as_str() {
                "company" => ClientKind::Company,
                _ => ClientKind::Person,
            },
            name: row.get("name")?,
            email: row.get("email")?,
            phone: row.get("phone")?,
            address: row.get("address")?,
            notes: row.get("notes")?,
            cin: row.get("cin")?,
            ice: row.get("ice")?,
            rc: row.get("rc")?,
            if_number: row.get("if_number")?,
        },
        created_at: row.get("created_at")?,
    })
}

/// The clients that match `query` (all of them when it is empty), in alphabetical order.
/// Compared here, not in SQL: SQLite knows neither accents nor Arabic letters.
fn list(file: &Connection, query: &str) -> Result<Vec<Client>, StoreError> {
    let mut all = file.prepare("SELECT * FROM clients")?;
    let mut clients = all
        .query_map([], read)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    clients.retain(|client| client.fields.matches(query));
    clients.sort_by_cached_key(|client| (fold(&client.fields.name), client.id));
    Ok(clients)
}

/// Changes the client `id`, or adds one when it is None.
fn save(file: &Connection, id: Option<i64>, fields: ClientFields) -> Result<Client, StoreError> {
    let fields = fields.checked()?;
    let sql = if id.is_some() {
        "UPDATE clients SET kind = :kind, name = :name, email = :email, phone = :phone,
            address = :address, notes = :notes, cin = :cin, ice = :ice, rc = :rc,
            if_number = :if_number, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = :id RETURNING *"
    } else {
        "INSERT INTO clients (id, kind, name, email, phone, address, notes, cin, ice, rc, if_number)
         VALUES (:id, :kind, :name, :email, :phone, :address, :notes, :cin, :ice, :rc, :if_number)
         RETURNING *"
    };
    let kind = match fields.kind {
        ClientKind::Person => "person",
        ClientKind::Company => "company",
    };
    let values = named_params! {
        ":id": id,
        ":kind": kind,
        ":name": fields.name,
        ":email": fields.email,
        ":phone": fields.phone,
        ":address": fields.address,
        ":notes": fields.notes,
        ":cin": fields.cin,
        ":ice": fields.ice,
        ":rc": fields.rc,
        ":if_number": fields.if_number,
    };
    Ok(file.query_row(sql, values, read)?)
}

fn delete(file: &Connection, id: i64) -> Result<(), StoreError> {
    match file.execute("DELETE FROM clients WHERE id = ?1", [id])? {
        0 => Err(StoreError::NotFound),
        _ => Ok(()),
    }
}

// `async` keeps these off the thread that draws the window.

#[tauri::command]
pub async fn list_clients(
    db: State<'_, Database>,
    query: String,
) -> Result<Vec<Client>, StoreError> {
    db.with(|file| list(file, &query))
}

#[tauri::command]
pub async fn save_client(
    db: State<'_, Database>,
    id: Option<i64>,
    fields: ClientFields,
) -> Result<Client, StoreError> {
    db.with(|file| save(file, id, fields))
}

#[tauri::command]
pub async fn delete_client(db: State<'_, Database>, id: i64) -> Result<(), StoreError> {
    db.with(|file| delete(file, id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_database;

    fn fields(kind: ClientKind, name: &str) -> ClientFields {
        ClientFields {
            kind,
            name: name.into(),
            email: None,
            phone: None,
            address: None,
            notes: None,
            cin: None,
            ice: None,
            rc: None,
            if_number: None,
        }
    }

    fn names(file: &Connection, query: &str) -> Vec<String> {
        let clients = list(file, query).unwrap();
        clients.into_iter().map(|c| c.fields.name).collect()
    }

    #[test]
    fn adds_changes_and_deletes() {
        let file = test_database();
        let person = fields(ClientKind::Person, "  Karim Test ");
        let added = save(&file, None, person).unwrap();
        assert_eq!(added.fields.name, "Karim Test");
        assert!(added.created_at.ends_with('Z'));

        let renamed = fields(ClientKind::Person, "Karima Test");
        let changed = save(&file, Some(added.id), renamed).unwrap();
        assert_eq!(changed.id, added.id);
        assert_eq!(names(&file, ""), ["Karima Test"]);

        delete(&file, added.id).unwrap();
        assert!(names(&file, "").is_empty());
        assert_eq!(delete(&file, added.id), Err(StoreError::NotFound));
        let gone = save(&file, Some(added.id), fields(ClientKind::Person, "X"));
        assert_eq!(gone.unwrap_err(), StoreError::NotFound);
        // A number is never given again: a contract could point at the wrong client.
        let next = save(&file, None, fields(ClientKind::Person, "Y")).unwrap();
        assert!(next.id > added.id);
    }

    #[test]
    fn keeps_only_the_fields_of_its_kind() {
        let file = test_database();
        let all = |kind| ClientFields {
            cin: Some("ab123456".into()),
            ice: Some("001234567 000089".into()),
            rc: Some("555".into()),
            if_number: Some(" ".into()),
            ..fields(kind, "Test")
        };
        let company = save(&file, None, all(ClientKind::Company)).unwrap();
        assert_eq!(company.fields.cin, None);
        assert_eq!(company.fields.ice.as_deref(), Some("001234567000089"));
        assert_eq!(company.fields.if_number, None);

        // The same client, turned into a person.
        let person = save(&file, Some(company.id), all(ClientKind::Person)).unwrap();
        assert_eq!(person.fields.cin.as_deref(), Some("AB123456"));
        assert_eq!((person.fields.ice, person.fields.rc), (None, None));
    }

    #[test]
    fn refuses_what_is_not_valid() {
        let file = test_database();
        let company = || fields(ClientKind::Company, "Test SARL");
        let refused = |fields| save(&file, None, fields).unwrap_err();
        let nameless = fields(ClientKind::Person, "  ");
        assert_eq!(refused(nameless), StoreError::NameMissing);
        for ice in ["12345", "٠٠١٢٣٤٥٦٧٠٠٠٠٨٩", "00123456700008X"] {
            let ice = Some(ice.into());
            assert_eq!(
                refused(ClientFields { ice, ..company() }),
                StoreError::IceInvalid
            );
        }
        for email in ["karim", "a@b", "a b@c.ma", "a@b@c.ma", "@c.ma", "a@c."] {
            let email = Some(email.into());
            assert_eq!(
                refused(ClientFields { email, ..company() }),
                StoreError::EmailInvalid
            );
        }
        let phone = Some("0".repeat(51));
        assert_eq!(
            refused(ClientFields { phone, ..company() }),
            StoreError::TooLong
        );
        assert!(names(&file, "").is_empty());
    }

    #[test]
    fn lists_in_alphabetical_order_and_searches() {
        let file = test_database();
        for name in ["Zahra", "élan SARL", "Atlas", "شركة الأمل"] {
            save(&file, None, fields(ClientKind::Company, name)).unwrap();
        }
        let phone = Some("06 12 34 56 78".into());
        let karim = fields(ClientKind::Person, "Karim");
        save(&file, None, ClientFields { phone, ..karim }).unwrap();

        assert_eq!(
            names(&file, ""),
            ["Atlas", "élan SARL", "Karim", "Zahra", "شركة الأمل"]
        );
        assert_eq!(names(&file, "ELAN"), ["élan SARL"]);
        assert_eq!(names(&file, "الامل"), ["شركة الأمل"]);
        assert_eq!(names(&file, "0612"), ["Karim"]);
    }
}
