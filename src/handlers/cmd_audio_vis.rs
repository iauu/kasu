use nom::Parser;
use slack_morphism::SlackChannelId;
use tracing::instrument;
use crate::lib::callback::Middleware;
use crate::lib::callback_impl::reply_in_thread::ReplyInThread;
use crate::lib::client::PartialClient;
use crate::lib::cmd::event::CmdParsedEvent;
use crate::lib::context::State;
use crate::lib::ctx_item::{HasChannelManager, Messageable, PartialUser};
use crate::state::BotState;

#[instrument(level = "info", fields(module = module_path!()), target = "audio_vis")]
pub(crate) async fn init_channel(
    event: CmdParsedEvent<(Option<SlackChannelId>,)>,
    messageable: Messageable,
    user: Option<PartialUser>,
    State::State(state): State<BotState>,
    partial_client: PartialClient,
    mgr_list: HasChannelManager
) -> Middleware<Option<String>, ReplyInThread, BotState> {
    None.into()
}