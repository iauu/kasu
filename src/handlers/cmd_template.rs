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
pub(crate) async fn set_template(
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

    let query = match event.arg.0.as_str() {
        "allowed" => sqlx::query("UPDATE main.channel_managed SET template_allowed = ? WHERE channel_id = ?"),
        "view_only" => sqlx::query("UPDATE main.channel_managed SET channel_managed.template_disallowed_post = ? WHERE channel_id = ?"),
        "denied" => sqlx::query("UPDATE main.channel_managed SET channel_managed.template_denied = ? WHERE channel_id = ?"),
        other => {
            return format!("Expected one of \"allowed\", \"view_only\" or \"denied\" as first argument, found \"{}\".", other).into();
        }
    };

    let up_count = query
        .bind(event.arg.1.0)
        .bind(channel.0.clone())
        .execute(&pool).await;
    let up_success = match up_count {
        Ok(v) => {
            v.rows_affected() > 0
        },
        Err(e) => false
    };
    if up_success {
        "Successfully set template".into()
    } else {
        "Fail to set template".into()
    }
    
}