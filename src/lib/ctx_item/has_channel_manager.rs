use async_trait::async_trait;
use slack_morphism::{SlackChannelId, SlackUserId};
use crate::lib::api::MessageData;
use crate::lib::context::{Context, StateTrait, TransformFromContext};

#[derive(Clone, Debug)]
pub struct GetChannelManagerList {
    pub channel_id: SlackChannelId,
    pub channel_managers: Vec<SlackUserId>
}

#[async_trait::async_trait]
impl<S> TransformFromContext<S> for GetChannelManagerList
where S: StateTrait {
    async fn transform_from_ctx(ctx: &Context<S>) -> Option<Self>
    where
        Self: Sized
    {

        let api = ctx.client.read().await.internal.read().await.api_client.clone();
        let channel_id  = ctx.channel_id.clone()?;
        let channel_managers = api.get_channel_manager(channel_id.clone()).await.ok()?;
        Some(
            GetChannelManagerList {
                channel_id,
                channel_managers
            }
        )
    }
}

#[derive(Clone, Debug)]
pub struct HasChannelManager {
    pub channel_id: SlackChannelId,
    pub user_id: SlackUserId,
    pub channel_managers: Vec<SlackUserId>,
}

#[async_trait::async_trait]
impl<S> TransformFromContext<S> for HasChannelManager
where S: StateTrait {
    async fn transform_from_ctx(ctx: &Context<S>) -> Option<Self>
    where
        Self: Sized
    {

        let api = ctx.client.read().await.internal.read().await.api_client.clone();
        let channel_id  = ctx.channel_id.clone()?;
        let user_id = ctx.user_id.clone()?;
        let message_ts = ctx.message_ts.clone()?;
        let ts = if let Some(t) = &ctx.thread_ts {
            t.clone()
        } else {
            message_ts
        };
        let channel_mgrs = GetChannelManagerList::transform_from_ctx(ctx).await?;
        if channel_mgrs.channel_managers.contains(&user_id) {
            Some(HasChannelManager {
                channel_id,
                user_id,
                channel_managers: channel_mgrs.channel_managers,
            })
        } else {
            let _ = api.chat_post_message(channel_id, Some(ts), MessageData::Raw("Channel manager required but you are not a channel manager".into())).await;
            None
        }
    }
}