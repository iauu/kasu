use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use slack_morphism::{SlackAppId, SlackChannelId, SlackUserId};
use slack_morphism::blocks::{SlackBlock, SlackBlockText, SlackRichTextElement, SlackRichTextInlineElement, SlackRichTextQuote, SlackRichTextSection, SlackRichTextStyle, SlackRichTextText, SlackSectionBlock};
use slack_morphism::prelude::{SlackRichTextBlock, SlackRichTextUser};
use sqlx::Row;
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tracing::instrument;
use crate::lib::api::{ChannelRestriction, MessageData, SendRestriction};
use crate::lib::client::PartialClient;
use crate::lib::cmd::event::CmdParsedEvent;
use crate::lib::context::State;
use crate::lib::ctx_item::{Messageable, PartialChannel, PartialUser};
use crate::lib::ctx_trait::Sendable;
use crate::lib::ws::event::{WebsocketChannelMemberJoinEvent, WebsocketCommandsChangedEvent};
use crate::state::BotState;

#[instrument(level = "info", fields(module = module_path!()), target = "slash_cmd_change")]
pub(crate) async fn slash_cmd_change(
    event: WebsocketCommandsChangedEvent,
    State::State(state): State<BotState>,
    partial_client: PartialClient
) -> ()  {
    let Some(channel_id) = &state.0.read().await.new_slack_cmd else {
        return;
    };

    let mut mapping: HashMap<SlackAppId, SlackUserId> = HashMap::new();
    let api_client = partial_client.read().await.api_client.clone();
    let app_ids = event.commands_updated.iter()
        .map(|x| x.app_id.clone())
        .collect::<HashSet<_>>()
        .union(
            &event.commands_removed.iter().map(|x| x.app_id.clone()).collect()
        )
        .map(|x| x.clone())
        .collect::<Vec<SlackAppId>>();

    let mut set = JoinSet::new();

    for app_id in app_ids {
        let api = api_client.clone();
        set.spawn( async move {
                api.get_app_profile(app_id).await
            }
        );
    }

    while let Some(res) = set.join_next().await {
        match res {
            Ok(Ok(profile)) => {
                if let Some(metadata) = profile.bot_user {

                    mapping.entry(profile.id).insert_entry(metadata.id);
                }
            },
            Ok(Err(e)) => {
                tracing::error!("Network: {}", e);
            },
            Err(e) => {
                tracing::error!("Error: {}", e);
            }
        }
    }



    let changed_message = event.commands_updated.into_iter().map(
        |entry| {

            let name = entry.name
                .replace("`", "");
            let mut e = vec![
                SlackRichTextElement::Section(
                    SlackRichTextSection::new(vec![
                        SlackRichTextInlineElement::Text(SlackRichTextText::new("Updated command ".into())),
                        SlackRichTextInlineElement::Text(SlackRichTextText::new(entry.name).with_style(SlackRichTextStyle::new().opt_code(Some(true)))),
                        SlackRichTextInlineElement::Text(SlackRichTextText::new(" by ".into())),
                        SlackRichTextInlineElement::User(SlackRichTextUser::new(mapping.get(&entry.app_id).cloned().unwrap_or(entry.app_id.0.into())))
                    ]
                )
            )];
            if (entry.usage.len() > 0) {
                let usage_text = entry.usage
                    .replace("<!channel", "[blocked]")
                    .replace("<!here", "[blocked]")
                    .split("\n")
                    .collect::<Vec<&str>>()
                    .join("\n> ");
                e.push(
                    SlackRichTextElement::Section(
                        SlackRichTextSection::new(vec![
                                SlackRichTextInlineElement::Text(SlackRichTextText::new("Usage:\n".into()))
                        ])
                    )
                );
                e.push(
                    SlackRichTextElement::Quote(
                        SlackRichTextQuote::new(
                            vec![
                                SlackRichTextInlineElement::Text(SlackRichTextText::new(usage_text).into())
                            ]
                        )
                    )
                );
            }
            if entry.description.len() > 0 {
                let description_text = entry.description
                    .replace("<!channel", "[blocked]")
                    .replace("<!here", "[blocked]")
                    .split("\n")
                    .collect::<Vec<&str>>()
                    .join("\n> ");
                e.push(
                    SlackRichTextElement::Section(
                        SlackRichTextSection::new(vec![
                            SlackRichTextInlineElement::Text(SlackRichTextText::new("Description:\n".into()))
                        ])
                    )
                );
                e.push(
                    SlackRichTextElement::Quote(
                        SlackRichTextQuote::new(
                            vec![
                                SlackRichTextInlineElement::Text(SlackRichTextText::new(description_text).into())
                            ]
                        )
                    )
                );
            }
            SlackBlock::RichText(SlackRichTextBlock::new(e))
        }
    ).collect::<Vec<SlackBlock>>();
    let deleted_message = event.commands_removed.into_iter().map(
        |entry| {
            let name = entry.name
                .replace("`", "");
            SlackBlock::RichText(SlackRichTextBlock::new(vec![
                SlackRichTextElement::Section(
                    SlackRichTextSection::new(vec![
                        SlackRichTextInlineElement::Text(SlackRichTextText::new("Deleted command ".into())),
                        SlackRichTextInlineElement::Text(SlackRichTextText::new(entry.name).with_style(SlackRichTextStyle::new().opt_code(Some(true)))),
                        SlackRichTextInlineElement::Text(SlackRichTextText::new(" by ".into())),
                        SlackRichTextInlineElement::User(SlackRichTextUser::new(mapping.get(&entry.app_id).cloned().unwrap_or(entry.app_id.0.into())))
                    ]
                ))
            ]))
        }
    ).collect::<Vec<SlackBlock>>();
    if changed_message.len() > 0 {
        let _ = partial_client.read().await.api_client.chat_post_message(channel_id.clone(), None, MessageData::Blockkit(changed_message)).await;
    }
    if deleted_message.len() > 0 {
        let _ = partial_client.read().await.api_client.chat_post_message(channel_id.clone(), None, MessageData::Blockkit(deleted_message)).await;
    }
}
