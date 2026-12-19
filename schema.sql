CREATE TABLE IF NOT EXISTS channel_managed
(
    channel_id TEXT PRIMARY KEY,
    config INT NOT NULL DEFAULT 0,
    template_allowed TEXT NULL DEFAULT 'Hi {core_info_str}, welcome to stay here!',
    template_denied TEXT NULL DEFAULT  'Hi {core_info_str}, access have been blocked as this is a restricted channel.',
    template_disallowed_post TEXT NULL DEFAULT 'Hi {core_info_str}, you have been allowed to view the channel but not post in the channel.'
);

/*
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
*/

CREATE TABLE IF NOT EXISTS accepted(
    channel_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    PRIMARY KEY (channel_id, user_id),
    FOREIGN KEY (channel_id) REFERENCES channel_managed(channel_id)
);