use std::fmt::Display;
use serde::{Deserialize, Serialize};
use slack_morphism::{SlackChannelId, SlackChannelInfo, SlackTeamId, SlackTs, SlackUserId, SlackUserProfile};
use slack_morphism::blocks::SlackBlock;
use crate::lib::api::error::Error;

#[derive(Deserialize, Debug, Clone)]
pub struct PostMessageResponse {
    pub channel: SlackChannelId,
    pub ts: SlackTs,
    pub message: serde_json::Value
}

#[derive(Deserialize, Debug, Clone)]
pub struct RoleAssignment {
    pub role_id: String,
    pub users: Vec<SlackUserId>
}

#[derive(Deserialize, Debug, Clone)]
pub struct ListAssignmentsResponse {
    pub role_assignments: Vec<RoleAssignment>
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "snake_case")]
pub enum StrBoolean {
    True,
    False
}

impl From<bool> for StrBoolean {
    fn from(value: bool) -> Self {
        if value {
            Self::True
        } else {
            Self::False
        }
    }
}

impl Into<bool> for StrBoolean {
    fn into(self) -> bool {
        match self {
            Self::True => true,
            Self::False => false
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Preference {
    pub who_can_post: String,
    pub can_thread: String,
    pub enable_at_here: StrBoolean,
    pub enable_at_channel: StrBoolean
}

#[derive(Deserialize, Debug, Clone)]
pub struct OkResp {
    ok: bool
}

impl OkResp {
    pub(crate) fn as_result(&self) -> Result<(), Error> {
        match self.ok {
            true => Ok(()),
            false => Err(Error::RespNotOk)
        }
    }
}

#[derive(Deserialize, Debug, Clone)]
pub struct ConversationsCreateResponse {
    pub channel: SlackChannelInfo
}

#[derive(Deserialize, Debug, Clone)]
pub struct UserInfoResponse {
    pub user: SlackUserProfile
}

#[derive(Deserialize, Debug, Clone)]
pub struct PreparePhotoResponse {
    pub id: String,
    pub url: String
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy)]
pub enum SlackChannelPreference {
    Post,
    Thread,
    AtChannel,
    AtHere,
    Huddle
}

impl Display for SlackChannelPreference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let str = match self {
            SlackChannelPreference::Post => "who_can_post".to_string(),
            SlackChannelPreference::Thread => "can_thread".to_string(),
            SlackChannelPreference::AtChannel => "enable_at_channel".to_string(),
            SlackChannelPreference::AtHere => "enable_at_here".to_string(),
            SlackChannelPreference::Huddle => "can_huddle".to_string()
        };
        write!(f, "{}", str)
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ChannelPreferenceGet {
    pub pref_value: serde_json::Value
}
