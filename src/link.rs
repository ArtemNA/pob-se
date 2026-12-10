//! Parsing of `pob://` / `pob2://` protocol links and the build-site table.
//!
//! The table mirrors `Modules/BuildSiteTools.lua` of Path of Building Community
//! (PoE1 2.69.0) and Path of Building PoE2 (0.23.1).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Game {
    Poe1,
    Poe2,
}

impl Game {
    pub fn scheme(self) -> &'static str {
        match self {
            Game::Poe1 => "pob",
            Game::Poe2 => "pob2",
        }
    }

    /// Path segment on app.solvedexile.com.
    pub fn site_path(self) -> &'static str {
        match self {
            Game::Poe1 => "poe1",
            Game::Poe2 => "poe2",
        }
    }
}

pub struct Site {
    /// Protocol handler id, compared case-insensitively.
    pub id: &'static str,
    pub label: &'static str,
    /// Raw build code URL; `{}` is replaced by the build id.
    pub download: &'static str,
}

const POE1_SITES: &[Site] = &[
    Site {
        id: "maxroll",
        label: "Maxroll",
        download: "https://maxroll.gg/poe/api/pob/{}",
    },
    Site {
        id: "pobcodes",
        label: "pob.codes",
        download: "https://api.pob.codes/{}/raw",
    },
    Site {
        id: "pobbin",
        label: "pobb.in",
        download: "https://pobb.in/pob/{}",
    },
    Site {
        id: "poeninja",
        label: "poe.ninja",
        download: "https://poe.ninja/poe1/pob/raw/{}",
    },
    Site {
        id: "pastebin",
        label: "Pastebin.com",
        download: "https://pastebin.com/raw/{}",
    },
    Site {
        id: "pastebinproxy",
        label: "PastebinP.com",
        download: "https://pastebinp.com/raw/{}",
    },
    Site {
        id: "rentry",
        label: "Rentry.co",
        download: "https://rentry.co/paste/{}/raw",
    },
    Site {
        id: "poedb",
        label: "poedb.tw",
        download: "https://poedb.tw/pob/{}/raw",
    },
];

const POE2_SITES: &[Site] = &[
    Site {
        id: "maxroll",
        label: "Maxroll",
        download: "https://maxroll.gg/poe2/api/pob/{}",
    },
    Site {
        id: "pobbin",
        label: "pobb.in",
        download: "https://pobb.in/pob/{}",
    },
    Site {
        id: "poeninja",
        label: "poe.ninja",
        download: "https://poe.ninja/poe2/pob/raw/{}",
    },
    Site {
        id: "poe2db",
        label: "poe2db.tw",
        download: "https://poe2db.tw/pob/{}/raw",
    },
    Site {
        id: "pastebin",
        label: "Pastebin.com",
        download: "https://pastebin.com/raw/{}",
    },
    Site {
        id: "pastebinproxy",
        label: "PastebinP.com",
        download: "https://pastebinp.com/raw/{}",
    },
    Site {
        id: "rentry",
        label: "Rentry.co",
        download: "https://rentry.co/paste/{}/raw",
    },
];

pub fn sites(game: Game) -> &'static [Site] {
    match game {
        Game::Poe1 => POE1_SITES,
        Game::Poe2 => POE2_SITES,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct BuildLink {
    pub game: Game,
    pub site_label: &'static str,
    pub build_id: String,
    pub download_url: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LinkError {
    NotPobLink,
    UnknownSite { game: Game, site: String },
    BadBuildId(String),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::NotPobLink => write!(f, "Not a pob:// or pob2:// link."),
            LinkError::UnknownSite { game, site } => {
                let known: Vec<&str> = sites(*game).iter().map(|s| s.id).collect();
                write!(
                    f,
                    "Unknown build site \"{site}\" for {}://. Known: {}.",
                    game.scheme(),
                    known.join(", ")
                )
            }
            LinkError::BadBuildId(id) => write!(f, "Invalid build id \"{id}\"."),
        }
    }
}

/// Parses `pob://<site>/<id>` or `pob2://<site>/<id>`.
///
/// Matches PoB's own pattern `^pob:[/\\]*<id>[/\\]+(.+)`, but compares the
/// scheme and site id case-insensitively and trims trailing slashes, which
/// browsers sometimes append.
pub fn parse(uri: &str) -> Result<BuildLink, LinkError> {
    let uri = uri.trim();
    let (scheme, rest) = uri.split_once(':').ok_or(LinkError::NotPobLink)?;
    let game = match scheme.to_ascii_lowercase().as_str() {
        "pob" => Game::Poe1,
        "pob2" => Game::Poe2,
        _ => return Err(LinkError::NotPobLink),
    };

    let rest = rest.trim_start_matches(['/', '\\']);
    let (site_id, id) = rest
        .split_once(['/', '\\'])
        .ok_or_else(|| LinkError::BadBuildId(String::new()))?;
    let site = sites(game)
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case(site_id))
        .ok_or_else(|| LinkError::UnknownSite {
            game,
            site: site_id.to_string(),
        })?;

    // poe.ninja passes a query, e.g.
    // pob2://poeninja/overview/code?account=a-1&name=B&overview=forbidden-rites
    // PoB appends it to the download URL as is; do the same, but only where the
    // id is the last part of the URL template.
    let (path, query) = match id.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (id, None),
    };
    let path = path
        .trim_start_matches(['/', '\\'])
        .trim_end_matches(['/', '\\'])
        .replace('\\', "/");
    let id = match query {
        Some(q) => format!("{path}?{q}"),
        None => path.clone(),
    };
    let query_ok = query.is_none_or(|q| site.download.ends_with("{}") && is_valid_query(q));
    if !is_valid_id(&path) || !query_ok {
        return Err(LinkError::BadBuildId(id));
    }

    Ok(BuildLink {
        game,
        site_label: site.label,
        download_url: site.download.replace("{}", &id),
        build_id: id,
    })
}

/// Query strings: `key=value` pairs of URL-safe characters, no fragment.
fn is_valid_query(q: &str) -> bool {
    !q.is_empty()
        && q.len() <= 500
        && q.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '=' | '&' | '%' | '+')
        })
}

/// Ids are path fragments such as `Y6jHZomP3qPi` or `u/user/abc`. Anything
/// that could change the request target (fragment, `..`) is rejected.
fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
        && id
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// Normalizes a downloaded body into a PoB build code (base64 of deflated XML).
///
/// A code is base64 of zlib data, and a zlib stream starts with 0x78 and one
/// of 0x01/0x5E/0x9C/0xDA, which base64 renders as `eA`, `eF`, `eJ` or `eN`.
/// Checking that prefix keeps a plain-text page ("Too Many Requests", "This
/// paste has been removed") from being sent to Solved Exile as a build.
pub fn clean_code(body: &str) -> Option<String> {
    let code: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    let ok = code.len() >= 20
        && matches!(code.get(..2), Some("eA" | "eF" | "eJ" | "eN"))
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_'));
    ok.then_some(code)
}

/// The same encoding as JavaScript's `encodeURIComponent`.
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn solved_exile_url(game: Game, code: &str) -> String {
    format!(
        "https://app.solvedexile.com/{}#build={}",
        game.site_path(),
        encode_uri_component(code)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pobbin_poe1() {
        let l = parse("pob://pobbin/Y6jHZomP3qPi").unwrap();
        assert_eq!(l.game, Game::Poe1);
        assert_eq!(l.download_url, "https://pobb.in/pob/Y6jHZomP3qPi");
    }

    #[test]
    fn parses_poe2_variants() {
        let l = parse("pob2:poeninja/ABC").unwrap();
        assert_eq!(l.download_url, "https://poe.ninja/poe2/pob/raw/ABC");
        let l = parse("POB2:\\\\Maxroll\\xyz12/").unwrap();
        assert_eq!(l.download_url, "https://maxroll.gg/poe2/api/pob/xyz12");
        let l = parse("pob2://poe2db/q1w2").unwrap();
        assert_eq!(l.download_url, "https://poe2db.tw/pob/q1w2/raw");
    }

    #[test]
    fn site_tables_differ_per_game() {
        assert!(matches!(
            parse("pob2://pobcodes/a"),
            Err(LinkError::UnknownSite { .. })
        ));
        assert!(matches!(
            parse("pob://poe2db/a"),
            Err(LinkError::UnknownSite { .. })
        ));
        assert_eq!(
            parse("pob://pobcodes/abc").unwrap().download_url,
            "https://api.pob.codes/abc/raw"
        );
        assert_eq!(
            parse("pob://rentry/abc").unwrap().download_url,
            "https://rentry.co/paste/abc/raw"
        );
    }

    #[test]
    fn keeps_nested_ids() {
        let l = parse("pob://pobbin/u/someone/abc").unwrap();
        assert_eq!(l.download_url, "https://pobb.in/pob/u/someone/abc");
    }

    #[test]
    fn parses_poe_ninja_query_links() {
        let l = parse(
            "pob2://poeninja/overview/code?account=heygyus-0416&name=ResurrectForbidden&overview=forbidden-rites",
        )
        .unwrap();
        assert_eq!(
            l.download_url,
            "https://poe.ninja/poe2/pob/raw/overview/code?account=heygyus-0416&name=ResurrectForbidden&overview=forbidden-rites"
        );
        let l = parse("pob://poeninja/overview/code/?account=a%20b&name=C").unwrap();
        assert_eq!(
            l.download_url,
            "https://poe.ninja/poe1/pob/raw/overview/code?account=a%20b&name=C"
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(parse("https://pobb.in/x"), Err(LinkError::NotPobLink));
        assert_eq!(parse("pob3://pobbin/x"), Err(LinkError::NotPobLink));
        assert!(matches!(
            parse("pob://pobbin"),
            Err(LinkError::BadBuildId(_))
        ));
        // A query only where the id ends the URL template.
        assert!(matches!(
            parse("pob://poedb/a?b=c"),
            Err(LinkError::BadBuildId(_))
        ));
        assert!(matches!(
            parse("pob2://rentry/a?b=c"),
            Err(LinkError::BadBuildId(_))
        ));
        for bad in [
            "pob2://poeninja/a?",
            "pob2://poeninja/a?b c",
            "pob2://poeninja/a?b=\"x\"",
            "pob2://poeninja/a?b#c",
            "pob2://poeninja/a?b?c",
            "pob2://poeninja/a?b/c",
            "pob2://poeninja/?b=c",
        ] {
            assert!(matches!(parse(bad), Err(LinkError::BadBuildId(_))), "{bad}");
        }
        assert!(matches!(parse("pob://pobbin/a?b"), Ok(BuildLink { .. })));
        assert!(matches!(
            parse("pob://pobbin/a b"),
            Err(LinkError::BadBuildId(_))
        ));
        assert!(matches!(
            parse("pob://pobbin/../x"),
            Err(LinkError::BadBuildId(_))
        ));
        assert!(matches!(
            parse("pob://pobbin/a#x"),
            Err(LinkError::BadBuildId(_))
        ));
        assert!(matches!(
            parse("pob://pobbin/a%2F"),
            Err(LinkError::BadBuildId(_))
        ));
    }

    #[test]
    fn code_cleaning() {
        assert_eq!(
            clean_code(" eNrtfWlz27q_S-+/=abcd\r\nEFGH\n").as_deref(),
            Some("eNrtfWlz27q_S-+/=abcdEFGH")
        );
        assert_eq!(clean_code("<html>not found</html>"), None);
        // Plain-text error pages collapse to letters once spaces go.
        assert_eq!(clean_code("Too Many Requests Please try again later"), None);
        assert_eq!(clean_code("This paste has been removed by its owner"), None);
        assert_eq!(
            clean_code("eJyrVkrOz0tLTVGyUlBKzElVqgUAOGcGBA==").as_deref(),
            Some("eJyrVkrOz0tLTVGyUlBKzElVqgUAOGcGBA==")
        );
        assert_eq!(clean_code("short"), None);
    }

    #[test]
    fn encodes_like_js() {
        assert_eq!(encode_uri_component("a+b/c=d-e_f"), "a%2Bb%2Fc%3Dd-e_f");
        assert_eq!(
            solved_exile_url(Game::Poe2, "eN_x-"),
            "https://app.solvedexile.com/poe2#build=eN_x-"
        );
    }
}
