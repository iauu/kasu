use slack_morphism::{SlackChannelId, SlackUserId};
use sqlx::Row;
use tracing::instrument;
use crate::lib::api::{ChannelRestriction, MessageData, SendRestriction};
use crate::lib::callback::Middleware;
use crate::lib::callback_impl::reply_in_thread::ReplyInThread;
use crate::lib::client::PartialClient;
use crate::lib::cmd::event::CmdParsedEvent;
use crate::lib::cmd::parser::CaptureRest;
use crate::lib::context::State;
use crate::lib::ctx_item::{HasChannelManager, Messageable, PartialChannel, PartialUser};
use crate::lib::ctx_trait::{ThreadSendable, ToChannelId};
use crate::lib::ws::event::WebsocketMessageReceivedEvent;
use crate::state::BotState;

#[instrument(level = "info", fields(module = module_path!()), target = "set_perm")]
pub(crate) async fn end_kasu_welcome(
    event: CmdParsedEvent<(String, CaptureRest)>,
    messageable: Messageable,
    sender: Option<PartialUser>,
    State::State(state): State<BotState>,
    partial_client: PartialClient,
    _mgr: HasChannelManager
) -> Middleware<String, ReplyInThread, BotState> {
    let pool = state.read().await.db.clone();
    let channel = event.channel_id.get_channel_id().unwrap_or(messageable.channel_id.clone());

    let query_check_existing_config = sqlx::query("SELECT COUNT(*) FROM channel_managed WHERE channel_id = ?")
        .bind(channel.0.clone())
        .fetch_one(&pool).await.unwrap();

    let existing_config: u32 = query_check_existing_config.get(0);
    if existing_config == 0 {
        return "This channel have already not been registered. Run `k!init` to register.".into()
    }

    let query = sqlx::query("BEGIN TRANSACTION;
DELETE FROM main.accepted WHERE channel_id = ?;
DELETE FROM main.channel_managed WHERE channel_id = ?;
COMMIT;").bind(event.channel_id.0.clone()).bind(event.channel_id.0.clone());

    match query.execute(&pool).await {
        Ok(_) => "Successfully de-register",
        Err(_) => "Failed to de-register"
    }.into()
}