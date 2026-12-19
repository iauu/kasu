# kasu

A slack userbot to limit who can join/speak in your channel!

### How to setup
Create `.env` with the following content
```env
SUB_XOXC=
XOXC=
XOXD=
HOST=hackclub.enterprise.slack.com
TEAM_ID=
USER_ID=
```
(The host is the domain for sending API request to your the slack server. This might be different depends on your workspace, or in the case of enterprise, the enterprise the workspace is in)

`XOXC` and `XOXD` token can be obtained from inspecting an API request (such as posting message)

the XOXD token located at cookie at `d=` section. Please make sure the token is URL-encoded (do ot manually decode it)

the XOXC token located at the payload for the multipart form data. You can find this from a `chat.postMessage` when it is posting to a channel (not thread), which the xoxc token is `token` in the myltipart form data payload.

You would also need to create `assets/` folder and include `kasu_katie.png` and `kasu_shy.png` for the profile picture changing

`SUB_XOXC` token is used when you are in enterprise workspace. This can be obtained from Local Storage -> `localConfig_v2` `data["teams"]["T??????"]["token"]`. This is different to the enterprise token and is needed for certain API.

### What does this do

It can welcome you to the channel and also restrict who can access the channel (in additional to part where it scan for new slash command)

Command list:

`k!init` - Start the welcoming and restriction system (with default to permission: 31)

`k!rm <user>` - Remove someone from the whitelist and kick them from channel

`k!set <permission>` - Set the permission value for the limit (0 mean no restriction)

Permission list:

Bit 0, 1 (join):

0 - No restriction

1 - Restriction (bot not allowed)

2 - Restriction (invite by existing)

3 - Restriction (invite by channel manager)

Bit 2, 3(post):

0 - No restriction

1 - Restriction (bot not allowed)

2 - Restriction (invite by existing)

3 - Restriction (invite by channel manager)

Bit 4(post ext):

0 - Main channel restriction only

1 - Include thread restriction

`k!template <allowed|view_only|denied> <template>` - Set template for the 3 kind of message

The template allows any minijinja supported syntax with variable delimiter of `{` and `}` (so theoretically you can create more complex one)

The basic can be: `Hi {core_info_str}, you got added here because I think you have been interested about the bot and also might be using it, have fun in {channel_mention}!`

Variable include: `core_info_str`, `invited_mention`, `inviter_mention`, `channel_mention`, `invited_id`, `inviter_id`, `channel_id`

`k!end` - Stop the bot from welcoming in the channel and delete all associated data from the database

### How to make new interaction

You should create a handler in `./src/handlers` as a new module

Example:

```rust
use tracing::instrument;
use crate::lib::api::MessageData;
use crate::lib::ws::event::WebsocketMessageReceivedEvent;
use crate::lib::ctx_item::Messageable;
use crate::lib::ctx_trait::{Sendable, ThreadSendable};

#[instrument(level = "info", fields(module = module_path!()), target = "msg_respond")]
pub(crate) async fn msg_respond(event: WebsocketMessageReceivedEvent, messagable: Messageable) -> () {
    let text = event.text.unwrap_or("N/A".to_string());
    tracing::info!("Received text: {text}");
    if text.to_lowercase().contains("hi kasu") {
        match  messagable.reply_in_thread(MessageData::Raw("Hello!".to_string())).await {
            Ok(ts) => {
                tracing::info!("Send successful: {}", ts);
            }
            Err(e) => {
                tracing::error!("Failed to send message: {}", e);
            }
        }

    }
}
```

This would only receive message received event from websocket, and only when the channel is messageable (defined by the channel_id and the message_ts presence in the event such that it cana reply correctly)

Then you should spawn the handler in `main`

Example:

```rust
    spawn_handler(&client.read().await.event_dispatcher, handlers::msg_respond::msg_respond);
```

This would allow the handler to listen to income event and enact on it.

### TODO

API List:
- [ ] Slash command invoke
- [ ] Blockkit interaction
- [x] Channel Send Restriction
- [x] Channel Restriction
- [ ] group Restriction
- [x] Channel manager read

Websocket:
- [x] User channel join
- [ ] User group join
- [ ] Message subtype