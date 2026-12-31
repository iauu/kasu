use std::collections::HashMap;
use std::fmt::Display;
use serde::{Deserialize, Serialize};
use slack_morphism::{SlackAppId, SlackChannelId, SlackChannelInfo, SlackFileId, SlackFileUploadUrl, SlackIcon, SlackTeamId, SlackTs, SlackUserId, SlackUserProfile};
use slack_morphism::blocks::SlackBlock;
use sqlx::types::Json;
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
    #[serde(default)]
    pub pref_value: serde_json::Value
}

#[derive(Deserialize, Debug, Clone)]
pub struct ChannelPermission {
    #[serde(default)]
    pub user: Vec<SlackUserId>
}

#[derive(Clone, Debug, Deserialize)]
pub struct SlashCommand {
    pub usage: String,
    #[serde(rename = "desc")]
    pub description: String,
    pub name: String,
    #[serde(rename = "type", default)]
    _internal_type: Option<String>, // "app"
    #[serde(rename = "app")]
    pub app_id: SlackAppId
}

#[derive(Deserialize, Debug, Clone)]
pub struct BotUserMetadata {
    pub id: SlackUserId,
    pub username: String,
    pub membership_count: Option<u64>
}

#[derive(Deserialize, Debug, Clone)]
pub struct SlackAppProfile {
    pub id: SlackAppId,
    pub name: String,
    pub developer_name: Option<String>,
    pub desc: Option<String>,
    pub commands: Option<HashMap<String, SlashCommand>>,
    #[serde(flatten)]
    pub flags: SlackAppFlags,
    pub app_user_id: Option<String>, // ???
    pub long_desc: Option<String>,
    pub long_desc_formatted: Option<String>,
    pub url: Option<String>,
    pub support_url: Option<String>,
    pub config_url: Option<String>,
    pub youtube_url: Option<String>,
    pub app_card_color: Option<String>,
    pub installation_summary: Option<String>,
    pub team_id: SlackTeamId,
    pub owner_ids: Option<Vec<SlackUserId>>,
    pub org_status: Option<String>,
    // security_compliance: {}
    pub enterprise_id: Option<String>,
    pub date_installed: Option<u64>,
    // categories: {}
    #[serde(flatten)]
    pub icon: Option<SlackIcon>,
    pub bot_user: Option<BotUserMetadata>,
    // auth: {...}
    // app_home_metadata: {...}
}
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SlackAppFlags {
    pub is_xoxa_app: Option<bool>,
    pub is_directory_published: Option<bool>,
    pub is_directory_approved: Option<bool>,
    pub is_distributed: Option<bool>,
    pub is_slack_integration: Option<bool>,
    pub user_can_manage: Option<bool>,
    pub is_external: Option<bool>,
    pub is_installed: Option<bool>,
    pub is_workflow_app: Option<bool>,
    pub is_certified: Option<bool>,
    pub is_ai_app: Option<bool>,
    pub is_agent_app: Option<bool>,
    pub is_search_app: Option<bool>,
    pub is_agent_response_mode_enabled: Option<bool>,
    pub is_shown_as_agent: Option<bool>,
    pub is_interactable: Option<bool>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct SlackApiAppsProfileGetResponse {
    pub app_profile: SlackAppProfile
}

#[derive(Deserialize, Debug, Clone)]
pub struct SlackFileUploadUrlResponse {
    pub file: SlackFileId,
    pub upload_url: SlackFileUploadUrl
}