//! The login file of a Codex profile, `<config>/auth.json`. It holds the
//! keys and tokens of the login, which the plugin reads as text, as Codex
//! does. The agent part reads it to tell whether a profile is logged in,
//! the provider part to find the accounts of its folders and to send
//! their requests. A key is never logged or put in the text of a need.

use otty_plugin_sdk::{files, keys};
use serde::Deserialize;

/// The name of the login file in the config folder.
const AUTH_FILE: &str = "auth.json";

/// The most bytes of `auth.json` the plugin reads.
const AUTH_FILE_BYTES: u32 = 64 * 1024;

/// The parts of `auth.json` that tell about the login.
#[derive(Debug, Deserialize)]
struct AuthFields {
    /// How Codex logs in: `apikey` or `chatgpt`. Older files have none.
    auth_mode: Option<String>,
    /// The key of a login with an API key.
    #[serde(rename = "OPENAI_API_KEY", default)]
    api_key: Option<String>,
    tokens: Option<Tokens>,
}

/// The tokens of a ChatGPT login.
#[derive(Debug, Deserialize)]
struct Tokens {
    /// A JWT that tells who logged in: the email, the account and the
    /// plan. Only its claims are read.
    #[serde(default)]
    id_token: Option<String>,
    #[serde(default)]
    access_token: Option<String>,
    /// The ChatGPT workspace of the login.
    account_id: Option<String>,
}

/// What the id token of a ChatGPT login tells of it.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct IdClaims {
    email: Option<String>,
    #[serde(rename = "https://api.openai.com/auth")]
    auth: Option<ChatgptClaims>,
}

impl IdClaims {
    /// The email of the login.
    pub(crate) fn email(&self) -> Option<&str> {
        filled(self.email.as_deref())
    }

    /// The ChatGPT workspace of the login.
    pub(crate) fn account_id(&self) -> Option<&str> {
        let auth = self.auth.as_ref()?;

        filled(auth.chatgpt_account_id.as_deref())
    }

    /// The code of the plan, such as `plus` or `pro`.
    pub(crate) fn plan_type(&self) -> Option<&str> {
        let auth = self.auth.as_ref()?;

        filled(auth.chatgpt_plan_type.as_deref())
    }
}

/// The ChatGPT part of the id token.
#[derive(Debug, Deserialize)]
struct ChatgptClaims {
    chatgpt_account_id: Option<String>,
    chatgpt_plan_type: Option<String>,
}

/// The login file of a profile, read through the host.
#[derive(Debug)]
pub(crate) struct AuthFile {
    fields: AuthFields,
}

impl AuthFile {
    /// The login file of the profile in `folder`; `None` when it is
    /// missing, broken or of another shape.
    pub(crate) fn read(folder: &str) -> Option<Self> {
        let path = format!("{folder}/{AUTH_FILE}");
        let bytes = files::read(&path, AUTH_FILE_BYTES).ok()?;
        let fields = serde_json::from_slice(&bytes).ok()?;

        Some(Self { fields })
    }

    /// Whether the file holds an API key or the token of a ChatGPT login.
    pub(crate) fn is_logged_in(&self) -> bool {
        self.has_api_key() || self.has_access_token()
    }

    /// Whether the account is paid for by an API key.
    ///
    /// The `auth_mode` decides when the file has one, as Codex itself reads
    /// it: older versions kept a key next to a ChatGPT login. A file with
    /// no mode is an API key login when it holds a key.
    pub(crate) fn is_api_key(&self) -> bool {
        match &self.fields.auth_mode {
            Some(mode) => mode.replace('_', "").eq_ignore_ascii_case("apikey"),
            None => self.has_api_key(),
        }
    }

    /// Whether the file holds an API key.
    pub(crate) fn has_api_key(&self) -> bool {
        self.api_key().is_some()
    }

    /// Whether the file holds the access token of a ChatGPT login.
    pub(crate) fn has_access_token(&self) -> bool {
        self.access_token().is_some()
    }

    /// The API key, when the file holds one.
    pub(crate) fn api_key(&self) -> Option<&str> {
        filled(self.fields.api_key.as_deref())
    }

    /// The access token of a ChatGPT login, when the file holds one.
    pub(crate) fn access_token(&self) -> Option<&str> {
        filled(self.tokens()?.access_token.as_deref())
    }

    /// The ChatGPT workspace the tokens name, when they name one.
    pub(crate) fn account_id(&self) -> Option<&str> {
        filled(self.tokens()?.account_id.as_deref())
    }

    /// The ChatGPT workspace of the login: the one the tokens name, else
    /// the one of the id token.
    pub(crate) fn chatgpt_account_id(&self) -> Option<String> {
        if let Some(account_id) = self.account_id() {
            return Some(account_id.to_string());
        }

        self.id_claims().account_id().map(String::from)
    }

    /// What the id token tells of the login; nothing when there is no id
    /// token or it is not a JWT.
    pub(crate) fn id_claims(&self) -> IdClaims {
        let token =
            filled(self.tokens().and_then(|tokens| tokens.id_token.as_deref()));

        token
            .and_then(keys::jwt_claims)
            .and_then(|claims| serde_json::from_str(&claims).ok())
            .unwrap_or_default()
    }

    fn tokens(&self) -> Option<&Tokens> {
        self.fields.tokens.as_ref()
    }
}

/// `text` when it is not blank.
fn filled(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{ACCOUNT, as_part, host, path};

    /// The plugin reads `auth.json` itself and decodes the claims of the
    /// id token.
    #[test]
    fn the_claims_of_the_id_token_are_read() {
        let host = host();
        let folder = path(&host, ".codex-plus");

        let auth = as_part(&host, || AuthFile::read(&folder)).expect("read");
        let claims = auth.id_claims();

        assert_eq!(claims.email(), Some("dev@example.com"));
        assert_eq!(claims.plan_type(), Some("pro"));
    }

    #[test]
    fn the_account_id_of_the_tokens_is_read() {
        let host = host();
        let folder = path(&host, ".codex-plus");

        let auth = as_part(&host, || AuthFile::read(&folder)).expect("read");

        assert_eq!(
            auth.account_id(),
            Some("00000000-0000-4000-8000-0000000000c1")
        );
        assert!(auth.has_access_token());
        assert!(!auth.has_api_key());
    }

    /// A file whose tokens name no workspace still names it in the id
    /// token.
    #[test]
    fn the_chatgpt_account_comes_from_the_tokens_else_the_id_token() {
        let host = host();
        let read = |name: &str| {
            let folder = path(&host, name);

            as_part(&host, || {
                AuthFile::read(&folder)
                    .and_then(|auth| auth.chatgpt_account_id())
            })
        };

        assert_eq!(read(".codex-plus").as_deref(), Some(ACCOUNT));
        assert_eq!(read(".codex-idtoken").as_deref(), Some(ACCOUNT));
        assert_eq!(read(".codex-nameless"), None);
    }
}
