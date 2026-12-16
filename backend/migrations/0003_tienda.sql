CREATE TABLE public."StoreSettings" (
    id integer DEFAULT 1 NOT NULL,
    config jsonb NOT NULL,
    CONSTRAINT "StoreSettings_pkey" PRIMARY KEY (id),
    CONSTRAINT "StoreSettings_single_row" CHECK (id = 1)
);

CREATE TABLE public."DeliveryOptions" (
    id text NOT NULL,
    name text NOT NULL,
    detail text,
    kind text NOT NULL,
    pricing text NOT NULL,
    price numeric(12,2),
    free_from numeric(12,2),
    active boolean DEFAULT true NOT NULL,
    "position" integer NOT NULL,
    CONSTRAINT "DeliveryOptions_pkey" PRIMARY KEY (id),
    CONSTRAINT "DeliveryOptions_kind_check" CHECK (kind IN ('pickup', 'shipping')),
    CONSTRAINT "DeliveryOptions_pricing_check" CHECK (pricing IN ('free', 'fixed', 'arrange'))
);

ALTER TABLE public."Orders"
    ADD COLUMN delivery_name text,
    ADD COLUMN delivery_kind text,
    ADD COLUMN delivery_pricing text,
    ADD COLUMN delivery_cost numeric(12,2);

CREATE FUNCTION pg_temp.tienda_text(cfg jsonb, key text, max_len integer) RETURNS text
LANGUAGE sql IMMUTABLE AS $fn$
    SELECT CASE
        WHEN jsonb_typeof(cfg -> key) = 'string'
        THEN btrim(left(btrim(cfg ->> key, E' \t\r\n'), max_len), E' \t\r\n')
        ELSE ''
    END
$fn$;

CREATE FUNCTION pg_temp.tienda_link_ok(href text) RETURNS boolean
LANGUAGE sql IMMUTABLE AS $fn$
    SELECT href !~ '[[:cntrl:]]'
       AND (
            (left(href, 1) = '/' AND left(href, 2) <> '//' AND left(href, 2) <> '/' || chr(92))
            OR href ~* '^https?://'
       )
$fn$;

INSERT INTO public."StoreSettings" (id, config)
SELECT 1, jsonb_build_object(
    'visible', true,
    'palette', 'rosa',
    'announcement', jsonb_build_object(
        'enabled', true,
        'text', 'Retiro gratis en Candelaria. Envíos a todo el país.',
        'link', NULL
    ),
    'banner', COALESCE(
        (
            SELECT jsonb_build_object(
                'eyebrow', pg_temp.tienda_text(b.config, 'eyebrow', 80),
                'title_main', pg_temp.tienda_text(b.config, 'title_main', 80),
                'title_accent', pg_temp.tienda_text(b.config, 'title_accent', 80),
                'subtitle', pg_temp.tienda_text(b.config, 'subtitle', 600),
                'cta_label', pg_temp.tienda_text(b.config, 'cta_label', 40),
                'cta_href', CASE
                    WHEN pg_temp.tienda_text(b.config, 'cta_href', 240) = ''
                         AND pg_temp.tienda_text(b.config, 'cta_label', 40) = '' THEN ''
                    WHEN pg_temp.tienda_text(b.config, 'cta_href', 240) <> ''
                         AND pg_temp.tienda_link_ok(pg_temp.tienda_text(b.config, 'cta_href', 240))
                        THEN pg_temp.tienda_text(b.config, 'cta_href', 240)
                    ELSE '/categoria'
                END,
                'image', CASE
                    WHEN pg_temp.tienda_text(b.config, 'image_source', 40) = 'custom'
                         AND jsonb_typeof(b.config -> 'custom_images') = 'array'
                         AND jsonb_typeof(b.config -> 'custom_images' -> 0) = 'string'
                         AND (b.config -> 'custom_images' ->> 0) ~* '^https?://'
                        THEN b.config -> 'custom_images' ->> 0
                    ELSE 'scene:banner'
                END
            )
            FROM public."Banner" b
            WHERE b.id = 1
              AND jsonb_typeof(b.config) = 'object'
              AND pg_temp.tienda_text(b.config, 'title_main', 80) <> ''
        ),
        jsonb_build_object(
            'eyebrow', 'Nueva colección',
            'title_main', 'Tu color,',
            'title_accent', 'a tu manera.',
            'subtitle', 'Labiales, bases, skincare y accesorios elegidos uno por uno.',
            'cta_label', 'Ver novedades',
            'cta_href', '/categoria',
            'image', 'scene:banner'
        )
    ),
    'sections', $sections$[
        {"id": "inicio-beneficios", "type": "benefits", "hidden": false, "data": {"items": [
            {"icon": "store", "title": "Retiro en Candelaria", "detail": "Coordinás y pasás por tu pedido"},
            {"icon": "truck", "title": "Envíos en la zona", "detail": "Llegamos hasta tu puerta"},
            {"icon": "globe", "title": "Envíos a todo el país", "detail": "Despachamos a donde estés"}
        ]}},
        {"id": "inicio-mas-vendidos", "type": "products", "hidden": false, "data": {"title": "Más vendidos", "mode": "best_sellers", "count": 4, "product_ids": []}},
        {"id": "inicio-paneles", "type": "image_text", "hidden": false, "data": {"panels": [
            {"title": "Labios que hablan", "body": "Colores con carácter para todos los días.", "cta_label": "Ver productos", "cta_href": "/categoria", "image": "scene:labial-grande"},
            {"title": "Piel que brilla", "body": "Bases y cuidado para una piel luminosa.", "cta_label": "Ver productos", "cta_href": "/categoria", "image": "scene:serum-grande"}
        ]}},
        {"id": "inicio-categorias", "type": "categories", "hidden": false, "data": {"title": "Categorías"}},
        {"id": "inicio-novedades", "type": "products", "hidden": false, "data": {"title": "Novedades", "mode": "newest", "count": 4, "product_ids": []}},
        {"id": "inicio-bienvenida", "type": "text", "hidden": false, "data": {"title": "Bienvenida a Cinnamon", "body": "Somos una tienda de Candelaria, Misiones, con maquillaje y accesorios elegidos uno por uno. Pasá a conocernos o pedí desde acá.", "cta_label": "", "cta_href": ""}}
    ]$sections$::jsonb
);

INSERT INTO public."DeliveryOptions" (id, name, detail, kind, pricing, price, free_from, active, "position")
VALUES
    ('entrega-retiro', 'Retiro en Candelaria', 'Coordinamos el horario por mensaje', 'pickup', 'free', NULL, NULL, true, 0),
    ('entrega-zona', 'Envío en la zona', 'Candelaria y alrededores', 'shipping', 'arrange', NULL, NULL, true, 1),
    ('entrega-pais', 'Envío a todo el país', 'Se acuerda el costo con la tienda', 'shipping', 'arrange', NULL, NULL, true, 2);
