use std::collections::HashMap;
use slack_morphism::{SlackChannelId, SlackUserId};
use sqlx::{Error, Row};
use tracing::instrument;
use crate::lib::api::{ChannelRestriction, MessageData, SendRestriction};
use crate::lib::api::model::SlackChannelPreference;
use crate::lib::client::PartialClient;
use crate::lib::cmd::event::CmdParsedEvent;
use crate::lib::context::State;
use crate::lib::ctx_item::{Messageable, PartialChannel, PartialUser};
use crate::lib::ctx_trait::Sendable;
use crate::lib::ws::event::WebsocketChannelMemberJoinEvent;
use crate::state::BotState;
use crate::utils::render_template;

#[instrument(level = "info", fields(module = module_path!()), target = "channel_join")]
pub(crate) async fn channel_join(
    event: WebsocketChannelMemberJoinEvent,
    channel: PartialChannel,
    user: PartialUser,
    State::State(state): State<BotState>,
    partial_client: PartialClient
) -> ()  {
    let pool = state.read().await.db.clone();

    if state.read().await.ignore_list.contains(&user.user_id) {
        tracing::warn!("Ignored {} as they are part of the ignore list", user.user_id);
        return;
    }

    let has_enrolled_task = sqlx::query("SELECT config, template_allowed, template_disallowed_post, template_denied FROM channel_managed WHERE channel_id = ?")
        .bind(channel.channel_id.0.clone())
        .fetch_one(&pool);
    let client = partial_client.read().await;
    let channel_managers_task = client.api_client.get_channel_manager(channel.channel_id.clone());
    let user_info_task = client.api_client.get_user_info(user.user_id.clone());
    let channel_info_task = client.api_client.get_channel_info(channel.channel_id.clone());
    let accepted_task = sqlx::query(
        "SELECT user_id FROM accepted WHERE channel_id = $1"
    )
        .bind(channel.channel_id.0.clone())
        .fetch_all(&pool);

    let channel_restriction = client.api_client.get_channel_permission(channel.channel_id.clone(), SlackChannelPreference::Post);

    let (
        has_enrolled, channel_managers,
        accepted, user_info, channel_info, rest_task
    ) = tokio::join!(has_enrolled_task, channel_managers_task, accepted_task, user_info_task, channel_info_task, channel_restriction);
    drop(client);
    let config_row = match has_enrolled {
        Ok(row) => row,
        Err(Error::RowNotFound) => {
            // No enrrollment
            return;
        }
        Err(e) => {
            tracing::error!("Failed to get enrollment information: {}", e);
            return;
        }
    };

    let config: u32 = config_row.get(0);
    let template_allowed: String = config_row.get(1);
    let template_disallowed_post: String = config_row.get(2);
    let template_denied: String = config_row.get(3);
    let accepted = accepted.unwrap();
    let channel_info = channel_info.unwrap();
    let user_info = user_info.unwrap();
    let restriction = rest_task.ok().flatten().map(|permission| permission.user);

    let mut join_flag = (config & 0b11) as u8;
    let mut post_flag = ((config >> 2) & 0b11) as u8;
    let extend_flag = ((config >> 1) & 0b1) as u8;

    let ori_post_flag = post_flag;

    if post_flag < join_flag {
        post_flag = join_flag;
    }

    if join_flag > 1 && !channel_info.flags.is_private.unwrap_or(true) {
        join_flag = 1;
    }

    let core_info_str = match &event.inviter {
        Some(inviter) => {
            format!("<@{}> which is invited by <@{}>", event.user.0, inviter.0)
        },
        None => {
            format!("<@{}> which is self-invited", event.user.0)
        }
    };

    let mut mapping: HashMap<&'static str, String> = HashMap::new();
    mapping.insert("core_info_str", core_info_str.clone());
    mapping.insert("invited_mention", format!("<@{}>", event.user.0));
    mapping.insert("inviter_mention", format!("<@{}>", event.inviter.clone().unwrap_or(event.user.clone()).0));
    mapping.insert("channel_mention", format!("<#{}>", event.channel.0));
    mapping.insert("invited_id", format!("{}", event.user.0));
    mapping.insert("inviter_id", format!("{}", event.inviter.clone().unwrap_or(event.user.clone()).0));
    mapping.insert("channel_id", format!("{}", event.channel.0));


    let mut join_allowed = false;
    let mut post_allowed = false;

    let accepted: Vec<String> = accepted
        .into_iter()
        .map(|row| row.get::<String, _>("user_id"))
        .collect();

    if accepted.contains(&user.user_id.0) {
        join_allowed = true;
        post_allowed = true;
    } else {
        let channel_managers = match channel_managers {
            Ok(x) => x,
            Err(e) => {
                tracing::error!("Failed to get channel managers: {}", e);
                let _ = channel.reply(MessageData::Raw(format!("Hi {core_info_str}, you was kept here as we failed to identify the channel manager... However, you might not be able to talk right now."))).await;
                return;
            }
        };

        join_allowed = match join_flag {
            0 => true,
            1 => !user_info.flags.is_bot.unwrap_or(true),
            2 => (&event.inviter).as_ref().map(|x| accepted.contains(&x.0)).unwrap_or(false),
            3 => (&event.inviter).as_ref().map(|x| channel_managers.contains(x)).unwrap_or(false),
            _ => unreachable!()
        };

        post_allowed = match post_flag {
            0 => true,
            1 => !user_info.flags.is_bot.unwrap_or(true),
            2 => (&event.inviter).as_ref().map(|x| accepted.contains(&x.0)).unwrap_or(false),
            3 => (&event.inviter).as_ref().map(|x| channel_managers.contains(x)).unwrap_or(false),
            _ => unreachable!()
        };

        if post_allowed {
            let _ = sqlx::query("INSERT INTO accepted (channel_id, user_id) VALUES (?, ?) ON CONFLICT DO NOTHING ")
                .bind(channel.channel_id.0.clone())
                .bind(user.user_id.0.clone())
                .execute(&pool).await.unwrap();
        }
    }

    if post_allowed {
        let client = partial_client.read().await;
        let accepted_task = sqlx::query(
            "SELECT user_id FROM accepted WHERE channel_id = $1"
        )
            .bind(channel.channel_id.0.clone())
            .fetch_all(&pool);
        let users_task = client.api_client.get_channel_members(channel.channel_id.clone());
        let (accepted, users) = tokio::join!(accepted_task, users_task);
        drop(client);

        if !(ori_post_flag == 0 && restriction.is_none()) {
            let accepted: Vec<SlackUserId> = accepted
                .unwrap()
                .into_iter()
                .map(|row| row.get::<String, _>("user_id"))
                .map(|user_id| SlackUserId(user_id))
                .collect();
            let intersection: Vec<SlackUserId> = users
                .unwrap()
                .into_iter()
                .filter(|x| accepted.contains(x))
                .collect();

            let _ = partial_client.read().await.api_client.update_channel_permission(channel.channel_id.clone(), ChannelRestriction {
                restriction: SendRestriction::CertainUser { user: intersection, allow_thread: extend_flag == 0 },
                allow_channel_ping: true,
                allow_here_ping: true,
            }).await;
        }
    }
    if !join_allowed {
        let _ = partial_client.read().await.api_client.remove_user(channel.channel_id.clone(), user.user_id).await;
    }
    let template = match (join_allowed, post_allowed) {
        (false, _) => template_denied,
        (true, false) => template_disallowed_post,
        (true, true) => template_allowed
    };

    let _ = channel.reply(MessageData::Raw(render_template(&template, mapping))).await;
}