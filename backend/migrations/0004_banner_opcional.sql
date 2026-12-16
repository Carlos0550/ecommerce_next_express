UPDATE public."StoreSettings"
SET config = jsonb_set(
    config,
    '{banner}',
    '{"enabled": true}'::jsonb
        || (config -> 'banner')
        || CASE
            WHEN config -> 'banner' ->> 'image' LIKE 'scene:%' THEN '{"image": ""}'::jsonb
            ELSE '{}'::jsonb
        END
)
WHERE jsonb_typeof(config -> 'banner') = 'object';
