pub mod error;
pub mod model;
pub mod common;

use std::path::Path;
use std::time::Duration;
pub use crate::lib::api::common::*;

use reqwest::Client;
use reqwest::header::{HeaderMap, HeaderValue};
use reqwest::multipart::Form;
use serde_json::json;
use slack_morphism::{SlackAppId, SlackAppManifest, SlackBotInfo, SlackChannelId, SlackChannelInfo, SlackFileId, SlackFileUploadUrl, SlackTeamId, SlackTs, SlackUser, SlackUserId};
use slack_morphism::api::{SlackApiChatPostMessageResponse, SlackApiConversationsCreateResponse, SlackApiConversationsInfoResponse, SlackApiConversationsMembersResponse, SlackApiUsersInfoResponse};
use tokio_tungstenite::tungstenite::http;
use tokio_tungstenite::tungstenite::http::request;
use url::Url;
use crate::lib::api::error::Error;
use crate::lib::api::model::{ChannelPermission, ChannelPreferenceGet, ListAssignmentsResponse, OkResp, Preference, PreparePhotoResponse, SlackApiAppsProfileGetResponse, SlackAppProfile, SlackChannelPreference, SlackFileUploadUrlResponse, UserInfoResponse};
use crate::lib::api::TokenKind::Xoxc;

#[derive(Clone, Debug)]
pub struct APIClient {
    host: String,
    sub_xoxc: Option<String>,
    xoxc: String,
    xoxd: String,
    reqwest_client: Client,
    team_id: SlackTeamId
}

macro_rules! parse_resp {
    ($text:expr, $t:ty) => {
        {
            let text_ref: &str = $text.as_ref();
            let model: $t = match serde_json::from_str(text_ref) {
                Ok(resp) => resp,
                Err(e) => {
                    tracing::error!("Failed request {e}, data: {text_ref}");
                    return Err(e.into());
                }
            };
            model
        }
    };
}

macro_rules! as_text {
    ($req:expr) => {
        $req.send().await?.text().await?
    };
}

macro_rules! parse_req {
    ($req:expr, $t:ty) => {
        {
            let text = as_text!($req);
            parse_resp!(text, $t)
        }
    };
}

#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Debug)]
enum TokenKind {
    SubXoxc,
    Xoxc
}

impl APIClient {
    pub fn new(sub_xoxc: Option<String>, xoxc: String, xoxd: String, host: String, team_id: SlackTeamId) -> Self {
        let mut headers = HeaderMap::new();

        headers.insert("Cookie", format!("tz=0; d={}", xoxd).parse().unwrap());
        Self {
            sub_xoxc,
            xoxc, xoxd,
            reqwest_client: Client::builder().default_headers(headers).build().unwrap(),
            host, team_id
        }
    }

    pub async fn chat_post_message(&self, channel: SlackChannelId, thread_ts: Option<SlackTs>, blocks: MessageData) -> Result<SlackTs, Error> {
        let mut form = self.get_base_form(TokenKind::Xoxc)
            .text("channel", channel.0)
            .text("type", "message")
            .text("client_msg_id", uuid::Uuid::new_v4().to_string());
        form = match blocks {
            MessageData::Raw(s) => { form.text("text", s) },
            MessageData::Blockkit(blocks) => { form.text("blocks", serde_json::to_string(&blocks)?) },
            MessageData::Multi(s, blocks) => {
                form.text("text", s)
                    .text("blocks", serde_json::to_string(&blocks)?)
            }
        };
        form = match thread_ts {
            Some(ts) => {
                form.text("thread_ts", ts.0)
            },
            None => form
        };
        let req = self.reqwest_client.post(&format!("https://{}/api/chat.postMessage", self.host)).multipart(form);

        let model = parse_req!(req, SlackApiChatPostMessageResponse);

        Ok(model.ts)
    }

    pub async fn get_channel_manager(&self, channel: SlackChannelId) -> Result<Vec<SlackUserId>, Error> {
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("entity_id", channel.0);
        let req = self.reqwest_client.post(&format!("https://{}/api/admin.roles.entity.listAssignments", self.host)).multipart(form);

        let model = parse_req!(req, ListAssignmentsResponse);

        let assignment = model.role_assignments.into_iter().filter(|assignment| assignment.role_id == "Rl0A").last();
        Ok(match assignment {
            Some(v) => v.users,
            None => vec![]
        })
    }

    pub async fn update_channel_permission(&self, channel: SlackChannelId, channel_restriction: ChannelRestriction) -> Result<(), Error> {
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("channel_id", channel.0)
            .text("prefs", serde_json::to_string::<Preference>(&channel_restriction.into())?);
        let req = self.reqwest_client.post(&format!("https://{}/api/channels.prefs.set", self.host)).multipart(form);

        parse_req!(req, OkResp).as_result()
    }

    pub async fn get_channel_permission(&self, channel: SlackChannelId, pref: SlackChannelPreference) -> Result<Option<ChannelPermission>, Error> {
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("channel_id", channel.0)
            .text("prefs", pref.to_string());
        let req = self.reqwest_client.post(&format!("https://{}/api/channels.prefs.get", self.host)).multipart(form);

        let value = parse_req!(req, ChannelPreferenceGet).pref_value;
        if value.is_null() || value.as_object().is_some_and(|obj| obj.is_empty()) {
            return Ok(None);
        }
        Ok(Some(serde_json::from_value(value)?))
    }

    fn get_base_form(&self, token_kind: TokenKind) -> reqwest::multipart::Form {
        reqwest::multipart::Form::new()
            .text("token",  match token_kind {
                TokenKind::Xoxc => self.xoxc.clone(),
                TokenKind::SubXoxc => self.sub_xoxc.clone().unwrap_or_else(|| self.xoxc.clone())
            })
    }

    pub async fn conversation_create(&self, name: String, is_private: bool) -> Result<SlackChannelInfo, Error> {
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("name", name)
            .text("team_id", self.team_id.0.clone())
            .text("is_private", is_private.to_string());
        let req = self.reqwest_client.post(&format!("https://{}/api/conversations.create", self.host)).multipart(form);

        Ok(parse_req!(req, SlackApiConversationsCreateResponse).channel)
    }

    pub async fn get_user_info(&self, user: SlackUserId) -> Result<SlackUser, Error> {
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("user", user.0);

        let req = self.reqwest_client.post(&format!("https://{}/api/users.info", self.host)).multipart(form);

        Ok(parse_req!(req, SlackApiUsersInfoResponse).user)
    }

    pub async fn change_channel_manager(&self, channels: Vec<SlackChannelId>, users: Vec<SlackUserId>, action: RoleAction) -> Result<(), Error> {
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("role_id", "Rl0A")
            .text("role_scopes", channels.into_iter().map(|s| s.to_string()).collect::<Vec<_>>().join(","))
            .text("user_ids", users.into_iter().map(|s| s.to_string()).collect::<Vec<_>>().join(","));

        let req = self.reqwest_client.post(&format!("https://{}/api/admin.roles.{}Members", self.host, action.to_string())).multipart(form);

        parse_req!(req, OkResp).as_result()
    }

    pub async fn add_user(&self, channel: SlackChannelId, users: Vec<SlackUserId>) -> Result<(), Error> {
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("role_id", "Rl0A")
            .text("channel", channel.to_string())
            .text("users", users.into_iter().map(|s| s.to_string()).collect::<Vec<_>>().join(","))
            .text("force", "true");

        let req = self.reqwest_client.post(&format!("https://{}/api/conversations.invite", self.host)).multipart(form);

        parse_req!(req, OkResp).as_result()
    }

    pub async fn remove_user(&self, channel: SlackChannelId, user: SlackUserId) -> Result<(), Error> {
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("channel", channel.to_string())
            .text("user", user.to_string());

        let req = self.reqwest_client.post(&format!("https://{}/api/conversations.kick", self.host)).multipart(form);

        parse_req!(req, OkResp).as_result()
    }

    #[cfg(feature = "photo")]
    async fn profile_prepare_photo<U>(&self, path: U) -> Result<PreparePhotoResponse, Error>
    where U: AsRef<Path>{
        let form = self.get_base_form(TokenKind::Xoxc)
            .file("image", path).await?;

        let req = self.reqwest_client.post(&format!("https://{}/api/users.preparePhoto", self.host)).multipart(form);

        Ok(parse_req!(req, PreparePhotoResponse))
    }

    async fn profile_set_photo(&self, id: String) -> Result<(), Error> {
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("id", id);

        let req = self.reqwest_client.post(&format!("https://{}/api/users.setPhoto", self.host)).multipart(form);

        parse_req!(req, OkResp).as_result()
    }

    #[cfg(feature = "photo")]
    pub async fn set_profile<U>(&self, path: U) -> Result<(), Error>
    where U : AsRef<Path> {
        let resp = self.profile_prepare_photo(path).await?;
        self.profile_set_photo(resp.id).await
    }

    pub async fn get_channel_info(&self, channel: SlackChannelId) -> Result<SlackChannelInfo, Error> {
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("channel", channel.0)
            .text("include_num_members", "true");;

        let req = self.reqwest_client.post(&format!("https://{}/api/conversations.info", self.host)).multipart(form);

        let result = parse_req!(req, SlackApiConversationsInfoResponse);
        Ok(result.channel)
    }

    pub async fn get_channel_members(&self, channel: SlackChannelId) -> Result<Vec<SlackUserId>, Error> {
        let form = self.get_base_form(TokenKind::SubXoxc)
            .text("channel", channel.0.clone());

        let mut member_list: Vec<SlackUserId> = Vec::new();
        let req = self.reqwest_client.post(&format!("https://{}/api/conversations.members", self.host)).multipart(form);
        let result = parse_req!(req, SlackApiConversationsMembersResponse);
        let (member, meta) = (result.members, result.response_metadata);
        let mut cursor = meta.map(|x| x.next_cursor).flatten();
        member_list.extend(member);
        loop {
            if let Some(cursor_id) = cursor {
                let form = self.get_base_form(TokenKind::SubXoxc)
                    .text("channel", channel.0.clone())
                    .text("cursor", cursor_id.0);
                let req = self.reqwest_client.post(&format!("https://{}/api/conversations.members", self.host)).multipart(form);
                let result = parse_req!(req, SlackApiConversationsMembersResponse);
                let (member, meta) = (result.members, result.response_metadata);
                cursor = meta.map(|x| x.next_cursor).flatten();
                member_list.extend(member);
            } else {
                break;
            }
        }

        Ok(member_list)
    }

    pub async fn get_app_profile(&self, app_id: SlackAppId) -> Result<SlackAppProfile, Error>{
        let form = self.get_base_form(TokenKind::Xoxc)
            .text("app", app_id.0)
            .text("bot_home_team", self.team_id.0.clone());

        let req = self.reqwest_client.post(&format!("https://{}/api/apps.profile.get", self.host)).multipart(form);

        Ok(parse_req!(req, SlackApiAppsProfileGetResponse).app_profile)
    }

    pub async fn slack_file_download(&self, url: String) -> Result<impl futures_core::Stream<Item = Result<bytes::Bytes, reqwest::Error>>, Error> {
        let parsed = Url::parse(&url)?;
        if let Some(domain) = parsed.domain() {
            if domain != "files.slack.com" {
                return Err(Error::DisallowedDownloadHost(url))
            }
        } else {
            return Err(Error::DisallowedDownloadHost(url))
        }
        if parsed.scheme() != "https" {
            return Err(Error::DisallowedDownloadHost(url))
        }

        let mut headers =
            HeaderMap::new();

        headers.insert("Cookie", HeaderValue::from_str(&format!("d={}", self.xoxd)).unwrap());

        let resp = self.reqwest_client.get(parsed.as_str()).timeout(Duration::from_secs(15)).headers(headers).send().await?.error_for_status()?;

        Ok(resp.bytes_stream())
    }

    pub async fn get_upload_url(&self, filename: String, length: u64) -> Result<SlackFileUploadUrlResponse, Error> {
        let form = self.get_base_form(Xoxc)
            .text("filename", filename)
            .text("length", length.to_string());
        let req = self.reqwest_client.post(&format!("https://{}/api/files.getUploadURL", self.host)).multipart(form);
        Ok(parse_req!(req, SlackFileUploadUrlResponse))
    }

    pub async fn upload_file<U: AsRef<Path>>(&self, file: U, channel_id: Option<SlackChannelId>, thread_ts: Option<SlackTs>) -> Result<SlackFileUploadUrlResponse, Error> {
        let length: u64 = tokio::fs::metadata(file.as_ref()).await?.len();
        let filename = file.as_ref().file_name().and_then(|n| n.to_str()).unwrap_or("upload.mp4").to_string();
        let resp = self.get_upload_url(filename.clone(), length).await?;
        let url = resp.upload_url;
        let file_id = resp.file;
        let form = Form::new().file("file", file).await?;
        self.reqwest_client.post(url.0.to_string()).multipart(form).send().await?.error_for_status()?;
        let mut form = self.get_base_form(Xoxc)
            .text("files",
                  serde_json::to_string(
                      &json!(
                          [
                              {
                                  "id": file_id,
                                  "title": filename
                              }
                          ]
                      )
                  ).unwrap()
            );
        if let Some(channel_id) = channel_id {
            form = form.text("channel_id", channel_id.0);
            if let Some(thread_ts) = thread_ts {
                form = form.text("thread_ts", thread_ts.0);
            }
        }
        let req = self.reqwest_client.post(&format!("https://{}/api/files.completeUpload", self.host)).multipart(form);
        parse_req!(req, OkResp);
        Ok(
            SlackFileUploadUrlResponse {
                file: file_id,
                upload_url: url,
            }
        )
    }

    pub async fn file_share(&self, file_id: SlackFileId, channel_id: SlackChannelId, thread_ts: Option<SlackTs>) -> Result<OkResp, Error> {
        let mut form = self.get_base_form(Xoxc)
            .text("files", file_id.0.to_string())
            .text("channel", channel_id.0.to_string());

        if let Some(thread_ts) = thread_ts {
            form = form.text("thread_ts", thread_ts.0);
        }

        let req = self.reqwest_client.post(&format!("https://{}/api/files.share", self.host)).multipart(form);
        Ok(parse_req!(req, OkResp))
    }

}