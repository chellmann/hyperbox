//! The LIST answer as Folders: SPECIAL-USE roles (RFC 6154), common and localized names when
//! the server gives none, and names people can read (modified UTF-7, RFC 3501 5.1.3).

use std::collections::{HashMap, HashSet};

use hyperbox_core::contract::model::FolderRole;
use hyperbox_core::contract::source::RemoteFolder;
use hyperbox_core::folder_names;
use imap_proto::NameAttribute;

use crate::session::Listed;

/// The selectable mailboxes, INBOX first, then in the server's order, then the ones of other
/// people and shared ones (`shared`: their namespace prefixes). `\Noselect` and `\NonExistent`
/// mailboxes hold no mail and are skipped. Names give a role only when no mailbox has that role
/// from the server (`folder_names`), and never to a shared mailbox: mail of this account must
/// not go to another person's Sent or Trash.
pub(crate) fn folders(listed: Vec<Listed>, shared: &[String]) -> Vec<RemoteFolder> {
    let top: HashSet<String> = listed
        .iter()
        .filter(|l| top_level(&l.path, l.delimiter.as_deref()))
        .map(|l| l.path.clone())
        .collect();
    let paths = path_names(&listed);
    let (mut folders, mut others): (Vec<_>, Vec<_>) = server_roles(listed)
        .into_iter()
        .partition(|f| !is_shared(&f.remote_id, shared));
    folder_names::assign_roles(&mut folders, |f| top.contains(&f.remote_id));
    for f in &mut others {
        // A virtual mailbox keeps its role: a copy in it must never be deleted.
        f.role = f.role.filter(|r| {
            matches!(
                r,
                FolderRole::All | FolderRole::Starred | FolderRole::Important
            )
        });
    }
    folders.append(&mut others);
    with_paths(folders, &paths)
}

/// Whether the mailbox is under one of the namespace prefixes of other people's or shared
/// mailboxes (RFC 2342).
pub(crate) fn is_shared(path: &str, shared: &[String]) -> bool {
    shared.iter().any(|prefix| path.starts_with(prefix))
}

/// The prefixes in a `* NAMESPACE` line of other people's and shared mailboxes: the second and
/// the third group. An empty prefix is left out, because it would match every mailbox.
pub(crate) fn shared_prefixes(line: &[u8]) -> Vec<String> {
    let mut prefixes = Vec::new();
    let (mut depth, mut group) = (0usize, 0usize);
    // The first string of a namespace is its prefix, the second its delimiter.
    let mut first = false;
    let text = String::from_utf8_lossy(line);
    let mut chars = text
        .strip_prefix("* NAMESPACE ")
        .unwrap_or_default()
        .chars();
    while let Some(c) = chars.next() {
        match c {
            '(' => {
                depth += 1;
                first = depth == 2;
            }
            ')' => {
                depth = depth.saturating_sub(1);
                group += usize::from(depth == 0);
            }
            // NIL: a group with no namespace.
            'N' | 'n' if depth == 0 => group += 1,
            '"' => {
                let mut value = String::new();
                while let Some(c) = chars.next().filter(|c| *c != '"') {
                    value.extend(if c == '\\' { chars.next() } else { Some(c) });
                }
                if std::mem::take(&mut first) && group > 0 && !value.is_empty() {
                    prefixes.push(value);
                }
            }
            _ => {}
        }
    }
    prefixes
}

/// A mailbox at the top of the account: no parent, or right under INBOX (servers such as
/// Courier and Cyrus keep every folder there: `INBOX.Archiv`).
fn top_level(path: &str, delimiter: Option<&str>) -> bool {
    let Some(d) = delimiter.filter(|d| !d.is_empty()) else {
        return true;
    };
    match path.split_once(d) {
        None => true,
        Some((parent, rest)) => parent.eq_ignore_ascii_case("INBOX") && !rest.contains(d),
    }
}

/// The selectable mailboxes with the server's roles only (Gmail).
pub(crate) fn server_folders(listed: Vec<Listed>) -> Vec<RemoteFolder> {
    let paths = path_names(&listed);
    with_paths(server_roles(listed), &paths)
}

/// The mailboxes whose mailbox at the top holds the account's own folders on some servers: it
/// is not a level that people made.
const OWN_ROOTS: [&str; 3] = ["INBOX", "[Gmail]", "[Google Mail]"];

/// Each mailbox's full name for people, by its path: every level decoded, with `/` between
/// them. Two mailboxes with the same last level (the INBOX of each shared account) stay apart,
/// and the sidebar makes its tree from it.
// ponytail: a "/" inside a level (possible where the delimiter is ".") reads as two levels.
fn path_names(listed: &[Listed]) -> HashMap<String, String> {
    let taken: HashSet<&str> = listed.iter().map(|l| l.path.as_str()).collect();
    listed
        .iter()
        .map(|l| {
            let Some(d) = l.delimiter.as_deref().filter(|d| !d.is_empty()) else {
                return (l.path.clone(), decoded(&l.path));
            };
            let path = match l.path.split_once(d) {
                Some((top, rest))
                    if !taken.contains(rest)
                        && OWN_ROOTS.iter().any(|r| r.eq_ignore_ascii_case(top)) =>
                {
                    rest
                }
                _ => &l.path,
            };
            let levels: Vec<String> = path.split(d).map(decoded).collect();
            (l.path.clone(), levels.join("/"))
        })
        .collect()
}

/// A Folder with no role shows its full name; one with a role is a mailbox of the account and
/// keeps its short one.
fn with_paths(
    mut folders: Vec<RemoteFolder>,
    paths: &HashMap<String, String>,
) -> Vec<RemoteFolder> {
    for f in folders.iter_mut().filter(|f| f.role.is_none()) {
        if let Some(name) = paths.get(&f.remote_id) {
            f.name.clone_from(name);
        }
    }
    folders
}

fn server_roles(listed: Vec<Listed>) -> Vec<RemoteFolder> {
    let mut folders: Vec<RemoteFolder> = listed
        .into_iter()
        .filter(|l| !l.attributes.iter().any(no_mail))
        .map(|l| {
            let special = l.attributes.iter().find_map(special_use);
            let role = special.or_else(|| {
                l.path
                    .eq_ignore_ascii_case("INBOX")
                    .then_some(FolderRole::Inbox)
            });
            let name = display_name(&l.path, l.delimiter.as_deref());
            RemoteFolder {
                remote_id: l.path,
                name,
                role,
            }
        })
        .collect();
    folders.sort_by_key(|f| f.role != Some(FolderRole::Inbox));
    folders
}

fn no_mail(attribute: &NameAttribute<'_>) -> bool {
    match attribute {
        NameAttribute::NoSelect => true,
        NameAttribute::Extension(e) => e.eq_ignore_ascii_case("\\NonExistent"),
        _ => false,
    }
}

fn special_use(attribute: &NameAttribute<'_>) -> Option<FolderRole> {
    Some(match attribute {
        NameAttribute::All => FolderRole::All,
        NameAttribute::Archive => FolderRole::Archive,
        NameAttribute::Drafts => FolderRole::Drafts,
        NameAttribute::Flagged => FolderRole::Starred,
        NameAttribute::Junk => FolderRole::Spam,
        NameAttribute::Sent => FolderRole::Sent,
        NameAttribute::Trash => FolderRole::Trash,
        NameAttribute::Extension(e) if e.eq_ignore_ascii_case("\\Important") => {
            FolderRole::Important
        }
        _ => return None,
    })
}

/// The last level of the path, decoded.
fn display_name(path: &str, delimiter: Option<&str>) -> String {
    decoded(match delimiter.filter(|d| !d.is_empty()) {
        Some(d) => path.rsplit(d).next().unwrap_or(path),
        None => path,
    })
}

/// One level of a path for people; INBOX shows as "Inbox".
fn decoded(level: &str) -> String {
    if level.eq_ignore_ascii_case("INBOX") {
        return "Inbox".into();
    }
    decode_utf7(level).unwrap_or_else(|| level.to_owned())
}

/// Modified UTF-7: `&` starts base64 of UTF-16BE (with `,` for `/`), `-` ends it, `&-` is `&`.
/// `None` when the text is not valid modified UTF-7.
pub(crate) fn decode_utf7(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('-')?;
        let encoded = &after[..end];
        if encoded.is_empty() {
            out.push('&');
        } else {
            let bytes = decode_base64_unpadded(&encoded.replace(',', "/"))?;
            let (pairs, remainder) = bytes.as_chunks::<2>();
            if !remainder.is_empty() {
                return None;
            }
            let units: Vec<u16> = pairs.iter().copied().map(u16::from_be_bytes).collect();
            out.push_str(&String::from_utf16(&units).ok()?);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

fn decode_base64_unpadded(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD_NO_PAD;
    STANDARD_NO_PAD.decode(text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(path: &str, attributes: Vec<NameAttribute<'static>>) -> Listed {
        Listed {
            path: path.into(),
            delimiter: Some("/".into()),
            attributes,
        }
    }

    #[test]
    fn maps_special_use_then_common_names() {
        let list = vec![
            listed("Archive", vec![]),
            listed("INBOX", vec![]),
            listed("Sent Items", vec![]),
            listed("Mail Sent", vec![NameAttribute::Sent]),
            listed("Trash", vec![]),
            listed("[Gmail]", vec![NameAttribute::NoSelect]),
            listed("Work/Travel", vec![]),
            listed(
                "Junk",
                vec![NameAttribute::Extension("\\HasNoChildren".into())],
            ),
        ];
        let folders = folders(list, &[]);
        let roles: Vec<_> = folders
            .iter()
            .map(|f| (f.remote_id.as_str(), f.name.as_str(), f.role))
            .collect();
        assert_eq!(
            roles,
            [
                ("INBOX", "Inbox", Some(FolderRole::Inbox)),
                ("Archive", "Archive", Some(FolderRole::Archive)),
                // The server named "Mail Sent" as \Sent, so "Sent Items" is a plain Folder.
                ("Sent Items", "Sent Items", None),
                ("Mail Sent", "Mail Sent", Some(FolderRole::Sent)),
                ("Trash", "Trash", Some(FolderRole::Trash)),
                ("Work/Travel", "Work/Travel", None),
                ("Junk", "Junk", Some(FolderRole::Spam)),
            ]
        );
    }

    /// Yandex: SPECIAL-USE on Sent and Spam, none on its archive, the names in modified
    /// UTF-7. The archive gets its role from the decoded name.
    #[test]
    fn a_localized_name_gives_a_role_only_the_server_did_not() {
        let list = vec![
            listed("INBOX", vec![]),
            listed(
                "&BB4EQgQ,BEAEMAQyBDsENQQ9BD0ESwQ1-",
                vec![NameAttribute::Sent],
            ),
            listed("&BCEEPwQwBDw-", vec![NameAttribute::Junk]),
            listed("&BBAEQARFBDgEMg-", vec![]),
        ];
        let roles: Vec<_> = folders(list, &[])
            .into_iter()
            .map(|f| (f.name, f.role))
            .collect();
        assert_eq!(
            roles,
            [
                ("Inbox".into(), Some(FolderRole::Inbox)),
                ("Отправленные".into(), Some(FolderRole::Sent)),
                ("Спам".into(), Some(FolderRole::Spam)),
                ("Архив".into(), Some(FolderRole::Archive)),
            ]
        );

        // The same server with an Archive mark elsewhere: "Архив" stays a plain folder.
        let list = vec![
            listed("INBOX", vec![]),
            listed("Archive", vec![NameAttribute::Archive]),
            listed("&BBAEQARFBDgEMg-", vec![]),
        ];
        let roles: Vec<_> = folders(list, &[]).into_iter().map(|f| f.role).collect();
        assert_eq!(
            roles,
            [Some(FolderRole::Inbox), Some(FolderRole::Archive), None]
        );

        // Under INBOX (Courier, Cyrus) a name counts; inside a person's own folder it does not.
        let dotted = |path: &str| Listed {
            path: path.into(),
            delimiter: Some(".".into()),
            attributes: vec![],
        };
        let list = vec![
            dotted("INBOX"),
            dotted("INBOX.Work.Archiv"),
            dotted("INBOX.Gesendet"),
            dotted("INBOX.Archiv"),
        ];
        let roles: Vec<_> = folders(list, &[])
            .into_iter()
            .map(|f| (f.remote_id, f.role))
            .collect();
        assert_eq!(
            roles,
            [
                ("INBOX".to_owned(), Some(FolderRole::Inbox)),
                ("INBOX.Work.Archiv".to_owned(), None),
                ("INBOX.Gesendet".to_owned(), Some(FolderRole::Sent)),
                ("INBOX.Archiv".to_owned(), Some(FolderRole::Archive)),
            ]
        );
    }

    /// Shared mailboxes: each keeps its owner in its name, and none takes a role from this
    /// account, not by its name and not by the server's mark.
    #[test]
    fn shared_mailboxes_show_their_path_and_take_no_role() {
        let list = vec![
            listed("shared", vec![NameAttribute::NoSelect]),
            listed("shared/ana@example.com/INBOX", vec![]),
            listed("shared/ana@example.com/Sent", vec![]),
            listed("shared/ana@example.com/Trash", vec![NameAttribute::Trash]),
            listed("shared/bob@example.com/INBOX", vec![]),
            listed("INBOX", vec![]),
            listed("INBOX/Entw&APw-rfe 2026", vec![]),
            listed("Sent", vec![]),
        ];
        let seen: Vec<_> = folders(list, &["shared/".into()])
            .into_iter()
            .map(|f| (f.name, f.role))
            .collect();
        assert_eq!(
            seen,
            [
                ("Inbox".to_owned(), Some(FolderRole::Inbox)),
                ("Entwürfe 2026".to_owned(), None),
                ("Sent".to_owned(), Some(FolderRole::Sent)),
                ("shared/ana@example.com/Inbox".to_owned(), None),
                ("shared/ana@example.com/Sent".to_owned(), None),
                ("shared/ana@example.com/Trash".to_owned(), None),
                ("shared/bob@example.com/Inbox".to_owned(), None),
            ]
        );
    }

    #[test]
    fn reads_the_prefixes_of_other_people_and_shared_mailboxes() {
        let read = |line: &str| shared_prefixes(line.as_bytes());
        assert_eq!(
            read(
                "* NAMESPACE ((\"\" \"/\")) ((\"user/\" \"/\")) ((\"shared/\" \"/\")(\"Public \\\"x/\" \"/\"))\r\n"
            ),
            ["user/", "shared/", "Public \"x/"]
        );
        assert_eq!(
            read(
                "* NAMESPACE ((\"INBOX.\" \".\")) NIL ((\"shared.\" \".\" \"X-P\" (\"a\" \"b\")))\r\n"
            ),
            ["shared."]
        );
        assert!(read("* NAMESPACE NIL NIL ((\"\" NIL))\r\n").is_empty());
        for input in crate::fuzz::inputs(b"()\"\\ NIL/a", 5000) {
            let _ = shared_prefixes(&[b"* NAMESPACE ", input.as_slice()].concat());
        }
    }

    #[test]
    fn survives_garbage_names() {
        for input in crate::fuzz::inputs(b"&-,+/AZaz09 \xc3\xa9", 5000) {
            let _ = decode_utf7(&String::from_utf8_lossy(&input));
        }
    }

    #[test]
    fn decodes_modified_utf7() {
        assert_eq!(decode_utf7("Entw&APw-rfe").as_deref(), Some("Entwürfe"));
        assert_eq!(decode_utf7("&ZeVnLIqe-").as_deref(), Some("日本語"));
        assert_eq!(decode_utf7("Tom &- Jerry").as_deref(), Some("Tom & Jerry"));
        assert_eq!(decode_utf7("bad &AP"), None);
    }
}
