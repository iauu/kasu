BEGIN TRANSACTION;

ALTER TABLE channel_managed
    ADD COLUMN template_allowed TEXT DEFAULT 'Hi {core_info_str}, welcome to stay here!';

ALTER TABLE channel_managed
    ADD COLUMN template_denied TEXT DEFAULT 'Hi {core_info_str}, access have been blocked as this is a restricted channel.';

ALTER TABLE channel_managed
    ADD COLUMN template_disallowed_post TEXT DEFAULT 'Hi {core_info_str}, you have been allowed to view the channel but not post in the channel.';

UPDATE channel_managed
SET
    template_allowed = COALESCE(template_allowed, 'Hi {core_info_str}, welcome to stay here!'),
    template_denied = COALESCE(template_denied, 'Hi {core_info_str}, access have been blocked as this is a restricted channel.'),
    template_disallowed_post = COALESCE(template_disallowed_post, 'Hi {core_info_str}, you have been allowed to view the channel but not post in the channel.');

COMMIT;