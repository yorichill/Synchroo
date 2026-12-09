//! Steam: the signed-in account and the Synchro games it holds, read from the
//! local Steam folder only (no Steam password or Web API key needed).

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::DetectedGame;

/// Synchro games sold on Steam: (app id, Synchro game id, name).
pub const SYNCHRO_STEAM_GAMES: &[(u32, &str, &str)] = &[
    (367520, "hollow-knight", "Hollow Knight"),
    (1030300, "silksong", "Hollow Knight: Silksong"),
    (1245620, "elden-ring", "Elden Ring"),
    (2561580, "horizon-zero-dawn", "Horizon Zero Dawn Remastered"),
    (
        1151640,
        "horizon-zero-dawn",
        "Horizon Zero Dawn Complete Edition",
    ),
];

/// SteamID64 of account 0; account id = SteamID64 - this.
const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SteamAccount {
    pub steam_id: String,
    pub account_name: String,
    pub persona_name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SteamGame {
    pub app_id: u32,
    pub game_id: String,
    pub name: String,
    pub installed: bool,
    /// Seen in the account's local Steam config: owned or played on this PC.
    pub in_account: bool,
    pub install_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SteamStatus {
    pub steam_found: bool,
    /// The account in use: the one chosen, or the last one signed in on this PC.
    pub account: Option<SteamAccount>,
    /// Every account that has signed in to Steam on this PC.
    pub accounts: Vec<SteamAccount>,
    pub games: Vec<SteamGame>,
}

pub fn detect() -> Vec<DetectedGame> {
    status(false, "")
        .games
        .into_iter()
        .filter_map(|g| {
            Some(DetectedGame {
                install_path: g.install_path?,
                game_id: g.game_id,
                name: g.name,
                launcher: crate::LauncherType::Steam,
            })
        })
        .collect()
}

/// Steam on this PC. The account and its games are read only with `use_account`;
/// `chosen` is a SteamID64 picked by the user, or empty for the last account signed in.
pub fn status(use_account: bool, chosen: &str) -> SteamStatus {
    let Ok(steam_dir) = steamlocate::SteamDir::locate() else {
        return SteamStatus {
            steam_found: false,
            account: None,
            accounts: vec![],
            games: vec![],
        };
    };
    let root = steam_dir.path();
    let accounts = read_accounts(root);
    let account = if !use_account {
        None
    } else if chosen.trim().is_empty() {
        read_account(root)
    } else {
        let id = chosen.trim();
        Some(
            accounts
                .iter()
                .find(|a| a.steam_id == id)
                .cloned()
                .unwrap_or(SteamAccount {
                    steam_id: id.to_string(),
                    account_name: String::new(),
                    persona_name: String::new(),
                }),
        )
    };
    let account_apps = account
        .as_ref()
        .map(|a| read_account_apps(root, &a.steam_id))
        .unwrap_or_default();
    let games = SYNCHRO_STEAM_GAMES
        .iter()
        .map(|&(app_id, game_id, name)| {
            let install_path = match steam_dir.find_app(app_id) {
                Ok(Some((app, library))) => {
                    Some(library.resolve_app_dir(&app).display().to_string())
                }
                _ => None,
            };
            SteamGame {
                app_id,
                game_id: game_id.into(),
                name: name.into(),
                installed: install_path.is_some(),
                in_account: install_path.is_some() || account_apps.contains(&app_id),
                install_path,
            }
        })
        .collect();
    SteamStatus {
        steam_found: true,
        account,
        accounts,
        games,
    }
}

/// The account Steam signs in with (MostRecent in config/loginusers.vdf).
fn read_account(root: &Path) -> Option<SteamAccount> {
    let text = std::fs::read_to_string(root.join("config").join("loginusers.vdf")).ok()?;
    account_from_loginusers(&text)
}

fn read_accounts(root: &Path) -> Vec<SteamAccount> {
    std::fs::read_to_string(root.join("config").join("loginusers.vdf"))
        .map(|t| accounts_from_loginusers(&t))
        .unwrap_or_default()
}

fn accounts_from_loginusers(text: &str) -> Vec<SteamAccount> {
    let vdf = parse_vdf(text);
    let Some(users) = vdf.get("users").and_then(Vdf::as_map) else {
        return vec![];
    };
    users
        .iter()
        .filter_map(|(id, user)| {
            let user = user.as_map()?;
            Some(SteamAccount {
                steam_id: id.clone(),
                account_name: user.get("AccountName")?.as_str()?.to_string(),
                persona_name: user
                    .get("PersonaName")
                    .and_then(Vdf::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect()
}

fn account_from_loginusers(text: &str) -> Option<SteamAccount> {
    let vdf = parse_vdf(text);
    let users = vdf.get("users")?.as_map()?;
    let account = |(id, user): (&String, &Vdf)| {
        let user = user.as_map()?;
        Some(SteamAccount {
            steam_id: id.clone(),
            account_name: user.get("AccountName")?.as_str()?.to_string(),
            persona_name: user
                .get("PersonaName")
                .and_then(Vdf::as_str)
                .unwrap_or("")
                .to_string(),
        })
    };
    let most_recent = users.iter().find(|(_, u)| {
        u.as_map()
            .and_then(|m| m.get("MostRecent").or_else(|| m.get("mostrecent")))
            .and_then(Vdf::as_str)
            == Some("1")
    });
    most_recent
        .or_else(|| users.iter().next())
        .and_then(account)
}

/// App ids listed in the account's userdata/<id>/config/localconfig.vdf.
fn read_account_apps(root: &Path, steam_id: &str) -> Vec<u32> {
    let Some(account_id) = steam_id
        .parse::<u64>()
        .ok()
        .and_then(|id| id.checked_sub(STEAM_ID64_BASE))
    else {
        return vec![];
    };
    let path = root
        .join("userdata")
        .join(account_id.to_string())
        .join("config")
        .join("localconfig.vdf");
    std::fs::read_to_string(path)
        .map(|t| apps_from_localconfig(&t))
        .unwrap_or_default()
}

fn apps_from_localconfig(text: &str) -> Vec<u32> {
    let vdf = parse_vdf(text);
    let apps = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"]
        .iter()
        .try_fold(&vdf, |node, key| node.get_ci(key));
    apps.and_then(Vdf::as_map)
        .map(|m| m.keys().filter_map(|k| k.parse().ok()).collect())
        .unwrap_or_default()
}

/// Valve's text KeyValues format, enough for Steam's config files.
#[derive(Debug, Clone, PartialEq)]
enum Vdf {
    Str(String),
    Map(BTreeMap<String, Vdf>),
}

impl Vdf {
    fn as_map(&self) -> Option<&BTreeMap<String, Vdf>> {
        match self {
            Vdf::Map(m) => Some(m),
            Vdf::Str(_) => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            Vdf::Map(_) => None,
        }
    }
    fn get(&self, key: &str) -> Option<&Vdf> {
        self.as_map()?.get(key)
    }
    /// Steam writes some keys with varying case ("Apps" / "apps").
    fn get_ci(&self, key: &str) -> Option<&Vdf> {
        self.as_map()?
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }
}

fn parse_vdf(text: &str) -> Vdf {
    let tokens = tokenize(text);
    let mut pos = 0;
    Vdf::Map(parse_map(&tokens, &mut pos))
}

#[derive(Debug, PartialEq)]
enum Token {
    Str(String),
    Open,
    Close,
}

fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => tokens.push(Token::Open),
            '}' => tokens.push(Token::Close),
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(other) => s.push(other),
                            None => break,
                        },
                        _ => s.push(c),
                    }
                }
                tokens.push(Token::Str(s));
            }
            c if c.is_whitespace() => {}
            c => {
                // Unquoted token.
                let mut s = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n.is_whitespace() || n == '{' || n == '}' || n == '"' {
                        break;
                    }
                    s.push(n);
                    chars.next();
                }
                tokens.push(Token::Str(s));
            }
        }
    }
    tokens
}

fn parse_map(tokens: &[Token], pos: &mut usize) -> BTreeMap<String, Vdf> {
    let mut map = BTreeMap::new();
    while *pos < tokens.len() {
        match &tokens[*pos] {
            Token::Close => {
                *pos += 1;
                break;
            }
            Token::Open => *pos += 1, // stray brace
            Token::Str(key) => {
                *pos += 1;
                match tokens.get(*pos) {
                    Some(Token::Open) => {
                        *pos += 1;
                        map.insert(key.clone(), Vdf::Map(parse_map(tokens, pos)));
                    }
                    Some(Token::Str(value)) => {
                        *pos += 1;
                        map.insert(key.clone(), Vdf::Str(value.clone()));
                    }
                    _ => break,
                }
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOGINUSERS: &str = r#"
"users"
{
	"76561198000000001"
	{
		"AccountName"		"old_account"
		"PersonaName"		"Old"
		"MostRecent"		"0"
	}
	"76561198000000002"
	{
		"AccountName"		"yori"
		"PersonaName"		"Yori \"le chill\""
		"MostRecent"		"1"
	}
}
"#;

    #[test]
    fn picks_the_most_recent_account() {
        let account = account_from_loginusers(LOGINUSERS).unwrap();
        assert_eq!(account.steam_id, "76561198000000002");
        assert_eq!(account.account_name, "yori");
        assert_eq!(account.persona_name, "Yori \"le chill\"");
        let all = accounts_from_loginusers(LOGINUSERS);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].account_name, "old_account");
    }

    #[test]
    fn reads_the_account_apps() {
        let text = r#"
"UserLocalConfigStore"
{
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"Apps"
				{
					"367520" { "LastPlayed" "1700000000" }
					"1245620" { }
				}
			}
		}
	}
	// comment
	"friends" { "x" "y" }
}
"#;
        let mut apps = apps_from_localconfig(text);
        apps.sort();
        assert_eq!(apps, vec![367520, 1245620]);
    }

    #[test]
    fn broken_files_give_nothing() {
        assert_eq!(account_from_loginusers("garbage {"), None);
        assert!(apps_from_localconfig("").is_empty());
    }
}
