
CREATE EXTENSION IF NOT EXISTS pg_trgm WITH SCHEMA public;

COMMENT ON EXTENSION pg_trgm IS 'text similarity measurement and index searching based on trigrams';

CREATE TYPE public."CategoryStatus" AS ENUM (
    'deleted',
    'active',
    'inactive'
);

CREATE TYPE public."CicloEstado" AS ENUM (
    'ABIERTO',
    'CERRADO'
);

CREATE TYPE public."EgresoCategoryStatus" AS ENUM (
    'deleted',
    'active',
    'inactive'
);

CREATE TYPE public."OrderStatus" AS ENUM (
    'PENDING',
    'PAID',
    'PROCESSING',
    'SHIPPED',
    'DELIVERED',
    'CANCELLED',
    'REFUNDED'
);

CREATE TYPE public."PaymentMethod" AS ENUM (
    'TARJETA',
    'EFECTIVO',
    'QR',
    'NINGUNO',
    'TRANSFERENCIA'
);

CREATE TYPE public."ProductState" AS ENUM (
    'active',
    'inactive',
    'draft',
    'out_stock',
    'deleted'
);

CREATE TYPE public."SaleSource" AS ENUM (
    'WEB',
    'CAJA'
);

CREATE TYPE public."UserRole" AS ENUM (
    'ADMIN',
    'CUSTOMER'
);

CREATE TABLE public."BusinessBankData" (
    id text NOT NULL,
    bank_name text NOT NULL,
    account_number text NOT NULL,
    account_holder text NOT NULL,
    "businessId" text NOT NULL,
    alias text,
    cbu text
);

CREATE TABLE public."BusinessData" (
    id text NOT NULL,
    name text NOT NULL,
    email text NOT NULL,
    phone text NOT NULL,
    address text NOT NULL,
    city text NOT NULL,
    state text NOT NULL,
    description text,
    business_image text,
    favicon text,
    type text,
    whatsapp_access_token text,
    whatsapp_api_key text,
    whatsapp_connected boolean DEFAULT false NOT NULL,
    whatsapp_enabled boolean DEFAULT false NOT NULL,
    whatsapp_phone_number text,
    whatsapp_session_id integer,
    whatsapp_webhook_secret text,
    whatsapp_allowed_remitents text,
    hero_image text,
    active_palette text DEFAULT 'kuromi'::text NOT NULL,
    banner_config jsonb,
    cc_vencimiento_dias integer DEFAULT 30 NOT NULL
);

CREATE TABLE public."Cart" (
    id integer NOT NULL,
    total numeric(12,2) DEFAULT 0.00 NOT NULL,
    "userId" integer NOT NULL
);

CREATE SEQUENCE public."Cart_id_seq"
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public."Cart_id_seq" OWNED BY public."Cart".id;

CREATE TABLE public."Categories" (
    id text NOT NULL,
    title text NOT NULL,
    image text,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    status public."CategoryStatus" DEFAULT 'active'::public."CategoryStatus" NOT NULL,
    deleted_at timestamp(3) without time zone
);

CREATE TABLE public."Ciclo" (
    id text NOT NULL,
    "cuentaId" text NOT NULL,
    estado public."CicloEstado" DEFAULT 'ABIERTO'::public."CicloEstado" NOT NULL,
    fecha_apertura timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    fecha_cierre timestamp(3) with time zone,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE TABLE public."ClienteCC" (
    id text NOT NULL,
    nombre text NOT NULL,
    telefono text NOT NULL,
    email text,
    direccion text,
    notas text,
    is_active boolean DEFAULT true NOT NULL,
    deleted_at timestamp(3) without time zone,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at timestamp(3) with time zone NOT NULL
);

CREATE TABLE public."CuentaCorriente" (
    id text NOT NULL,
    "clienteId" text NOT NULL,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE TABLE public."DeudaCC" (
    id text NOT NULL,
    "cicloId" text NOT NULL,
    cantidad integer DEFAULT 1 NOT NULL,
    titulo text NOT NULL,
    precio_unit numeric(12,2) NOT NULL,
    total numeric(12,2) NOT NULL,
    fecha date NOT NULL,
    notas text,
    is_active boolean DEFAULT true NOT NULL,
    deleted_at timestamp(3) without time zone,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at timestamp(3) with time zone NOT NULL
);

CREATE TABLE public."Egresos" (
    id text NOT NULL,
    title text NOT NULL,
    description text,
    amount numeric(12,2) DEFAULT 0.00 NOT NULL,
    payment_method public."PaymentMethod" NOT NULL,
    "categoryId" text NOT NULL,
    egreso_date date NOT NULL,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at timestamp(3) with time zone NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    deleted_at timestamp(3) without time zone,
    "userId" integer
);

CREATE TABLE public."EgresosCategories" (
    id text NOT NULL,
    title text NOT NULL,
    description text,
    color text,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    status public."EgresoCategoryStatus" DEFAULT 'active'::public."EgresoCategoryStatus" NOT NULL,
    deleted_at timestamp(3) without time zone
);

CREATE TABLE public."FAQ" (
    id text NOT NULL,
    question text NOT NULL,
    answer text NOT NULL,
    "position" integer DEFAULT 0 NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    deleted_at timestamp(3) without time zone,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at timestamp(3) with time zone NOT NULL
);

CREATE TABLE public."OrderItems" (
    id text NOT NULL,
    "productId" text NOT NULL,
    quantity integer DEFAULT 1 NOT NULL,
    price_has_changed boolean DEFAULT false NOT NULL,
    "cartId" integer NOT NULL,
    selected_options jsonb DEFAULT '[]'::jsonb NOT NULL
);

CREATE TABLE public."Orders" (
    id text NOT NULL,
    "userId" integer,
    items jsonb DEFAULT '[]'::jsonb NOT NULL,
    total numeric(12,2) DEFAULT 0.00 NOT NULL,
    payment_method text NOT NULL,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    buyer_email text,
    buyer_name text,
    "saleId" text,
    transfer_receipt_path text,
    buyer_phone text,
    subtotal numeric(12,2) DEFAULT 0.00,
    status public."OrderStatus" DEFAULT 'PENDING'::public."OrderStatus" NOT NULL,
    buyer_street text,
    buyer_city text,
    buyer_postal_code text,
    buyer_province text
);

CREATE TABLE public."PagoCC" (
    id text NOT NULL,
    "cicloId" text NOT NULL,
    monto numeric(12,2) NOT NULL,
    payment_method public."PaymentMethod" NOT NULL,
    fecha date NOT NULL,
    notas text,
    is_active boolean DEFAULT true NOT NULL,
    deleted_at timestamp(3) without time zone,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at timestamp(3) with time zone NOT NULL
);

CREATE TABLE public."PasswordResetToken" (
    id text NOT NULL,
    "userId" integer NOT NULL,
    "tokenHash" text NOT NULL,
    "expiresAt" timestamp(3) without time zone NOT NULL,
    "usedAt" timestamp(3) without time zone,
    "createdAt" timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE TABLE public."ProcessedMessage" (
    id text NOT NULL,
    created_at timestamp(3) without time zone DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE TABLE public."Products" (
    id text NOT NULL,
    title text NOT NULL,
    price numeric(12,2) DEFAULT 0.00 NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    images jsonb DEFAULT '[]'::jsonb NOT NULL,
    "categoryId" text,
    tags jsonb DEFAULT '[]'::jsonb,
    description text NOT NULL,
    state public."ProductState" DEFAULT 'active'::public."ProductState" NOT NULL,
    stock integer DEFAULT 1 NOT NULL,
    options jsonb DEFAULT '[]'::jsonb NOT NULL,
    deleted_at timestamp(3) without time zone
);

CREATE TABLE public."Sales" (
    id text NOT NULL,
    payment_method public."PaymentMethod" NOT NULL,
    source public."SaleSource" NOT NULL,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    "userId" integer,
    total numeric(12,2) DEFAULT 0.00 NOT NULL,
    tax numeric(12,2) DEFAULT 0.00 NOT NULL,
    "loadedManually" boolean DEFAULT false NOT NULL,
    "manualProducts" jsonb DEFAULT '[]'::jsonb,
    "paymentMethods" jsonb DEFAULT '[]'::jsonb,
    items jsonb DEFAULT '[]'::jsonb NOT NULL
);

CREATE TABLE public."User" (
    id integer NOT NULL,
    email text NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp(3) with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at timestamp(3) with time zone NOT NULL,
    name text NOT NULL,
    password text NOT NULL,
    profile_image text,
    phone text,
    shipping_city text,
    shipping_postal_code text,
    shipping_province text,
    shipping_street text,
    role public."UserRole" DEFAULT 'CUSTOMER'::public."UserRole" NOT NULL
);

CREATE SEQUENCE public."User_id_seq"
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public."User_id_seq" OWNED BY public."User".id;

CREATE TABLE public."WhatsAppAlbumBuffer" (
    id text NOT NULL,
    phone text NOT NULL,
    "albumId" text NOT NULL,
    data jsonb NOT NULL,
    updated_at timestamp(3) without time zone NOT NULL
);

CREATE TABLE public."WhatsAppSession" (
    phone text NOT NULL,
    "userId" integer NOT NULL,
    state text NOT NULL,
    "productData" jsonb DEFAULT '{}'::jsonb NOT NULL,
    "messageHistory" jsonb DEFAULT '[]'::jsonb NOT NULL,
    "lastActivity" timestamp(3) without time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    "lastUserMessage" timestamp(3) without time zone,
    "reminderSent" boolean DEFAULT false NOT NULL,
    "reminderSentAt" timestamp(3) without time zone
);

CREATE TABLE public."_ProductsToSales" (
    "A" text NOT NULL,
    "B" text NOT NULL
);

ALTER TABLE ONLY public."Cart" ALTER COLUMN id SET DEFAULT nextval('public."Cart_id_seq"'::regclass);

ALTER TABLE ONLY public."User" ALTER COLUMN id SET DEFAULT nextval('public."User_id_seq"'::regclass);

ALTER TABLE ONLY public."BusinessBankData"
    ADD CONSTRAINT "BusinessBankData_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."BusinessData"
    ADD CONSTRAINT "BusinessData_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."Cart"
    ADD CONSTRAINT "Cart_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."Categories"
    ADD CONSTRAINT "Categories_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."Ciclo"
    ADD CONSTRAINT "Ciclo_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."ClienteCC"
    ADD CONSTRAINT "ClienteCC_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."CuentaCorriente"
    ADD CONSTRAINT "CuentaCorriente_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."DeudaCC"
    ADD CONSTRAINT "DeudaCC_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."EgresosCategories"
    ADD CONSTRAINT "EgresosCategories_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."Egresos"
    ADD CONSTRAINT "Egresos_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."FAQ"
    ADD CONSTRAINT "FAQ_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."OrderItems"
    ADD CONSTRAINT "OrderItems_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."Orders"
    ADD CONSTRAINT "Orders_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."PagoCC"
    ADD CONSTRAINT "PagoCC_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."PasswordResetToken"
    ADD CONSTRAINT "PasswordResetToken_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."ProcessedMessage"
    ADD CONSTRAINT "ProcessedMessage_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."Products"
    ADD CONSTRAINT "Products_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."Sales"
    ADD CONSTRAINT "Sales_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."User"
    ADD CONSTRAINT "User_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."WhatsAppAlbumBuffer"
    ADD CONSTRAINT "WhatsAppAlbumBuffer_pkey" PRIMARY KEY (id);

ALTER TABLE ONLY public."WhatsAppSession"
    ADD CONSTRAINT "WhatsAppSession_pkey" PRIMARY KEY (phone);

ALTER TABLE ONLY public."_ProductsToSales"
    ADD CONSTRAINT "_ProductsToSales_AB_pkey" PRIMARY KEY ("A", "B");

CREATE INDEX "Cart_userId_idx" ON public."Cart" USING btree ("userId");

CREATE UNIQUE INDEX "Cart_userId_key" ON public."Cart" USING btree ("userId");

CREATE INDEX "Categories_created_at_idx" ON public."Categories" USING btree (created_at);

CREATE INDEX "Categories_deleted_at_idx" ON public."Categories" USING btree (deleted_at);

CREATE INDEX "Categories_status_is_active_idx" ON public."Categories" USING btree (status, is_active);

CREATE INDEX "Categories_title_idx" ON public."Categories" USING btree (title);

CREATE INDEX "Ciclo_cuentaId_estado_idx" ON public."Ciclo" USING btree ("cuentaId", estado);

CREATE INDEX "Ciclo_fecha_apertura_idx" ON public."Ciclo" USING btree (fecha_apertura);

CREATE INDEX "ClienteCC_created_at_idx" ON public."ClienteCC" USING btree (created_at);

CREATE INDEX "ClienteCC_is_active_deleted_at_idx" ON public."ClienteCC" USING btree (is_active, deleted_at);

CREATE UNIQUE INDEX "ClienteCC_nombre_telefono_key" ON public."ClienteCC" USING btree (nombre, telefono);

CREATE INDEX "ClienteCC_telefono_idx" ON public."ClienteCC" USING btree (telefono);

CREATE INDEX "CuentaCorriente_clienteId_idx" ON public."CuentaCorriente" USING btree ("clienteId");

CREATE UNIQUE INDEX "CuentaCorriente_clienteId_key" ON public."CuentaCorriente" USING btree ("clienteId");

CREATE INDEX "DeudaCC_cicloId_idx" ON public."DeudaCC" USING btree ("cicloId");

CREATE INDEX "DeudaCC_deleted_at_idx" ON public."DeudaCC" USING btree (deleted_at);

CREATE INDEX "DeudaCC_fecha_idx" ON public."DeudaCC" USING btree (fecha);

CREATE INDEX "EgresosCategories_created_at_idx" ON public."EgresosCategories" USING btree (created_at);

CREATE INDEX "EgresosCategories_deleted_at_idx" ON public."EgresosCategories" USING btree (deleted_at);

CREATE INDEX "EgresosCategories_status_is_active_idx" ON public."EgresosCategories" USING btree (status, is_active);

CREATE INDEX "EgresosCategories_title_idx" ON public."EgresosCategories" USING btree (title);

CREATE INDEX "Egresos_categoryId_idx" ON public."Egresos" USING btree ("categoryId");

CREATE INDEX "Egresos_created_at_idx" ON public."Egresos" USING btree (created_at);

CREATE INDEX "Egresos_deleted_at_idx" ON public."Egresos" USING btree (deleted_at);

CREATE INDEX "Egresos_egreso_date_idx" ON public."Egresos" USING btree (egreso_date);

CREATE INDEX "Egresos_payment_method_egreso_date_idx" ON public."Egresos" USING btree (payment_method, egreso_date);

CREATE INDEX "Egresos_userId_idx" ON public."Egresos" USING btree ("userId");

CREATE INDEX "FAQ_created_at_idx" ON public."FAQ" USING btree (created_at);

CREATE INDEX "FAQ_deleted_at_idx" ON public."FAQ" USING btree (deleted_at);

CREATE INDEX "FAQ_is_active_position_idx" ON public."FAQ" USING btree (is_active, "position");

CREATE INDEX "OrderItems_cartId_idx" ON public."OrderItems" USING btree ("cartId");

CREATE INDEX "OrderItems_productId_idx" ON public."OrderItems" USING btree ("productId");

CREATE INDEX "Orders_buyer_email_idx" ON public."Orders" USING btree (buyer_email);

CREATE INDEX "Orders_created_at_idx" ON public."Orders" USING btree (created_at);

CREATE INDEX "Orders_saleId_idx" ON public."Orders" USING btree ("saleId");

CREATE INDEX "Orders_status_idx" ON public."Orders" USING btree (status);

CREATE INDEX "Orders_userId_idx" ON public."Orders" USING btree ("userId");

CREATE INDEX "PagoCC_cicloId_idx" ON public."PagoCC" USING btree ("cicloId");

CREATE INDEX "PagoCC_deleted_at_idx" ON public."PagoCC" USING btree (deleted_at);

CREATE INDEX "PagoCC_fecha_idx" ON public."PagoCC" USING btree (fecha);

CREATE INDEX "PagoCC_payment_method_fecha_idx" ON public."PagoCC" USING btree (payment_method, fecha);

CREATE INDEX "PasswordResetToken_expiresAt_idx" ON public."PasswordResetToken" USING btree ("expiresAt");

CREATE UNIQUE INDEX "PasswordResetToken_tokenHash_key" ON public."PasswordResetToken" USING btree ("tokenHash");

CREATE INDEX "PasswordResetToken_userId_idx" ON public."PasswordResetToken" USING btree ("userId");

CREATE INDEX "ProcessedMessage_created_at_idx" ON public."ProcessedMessage" USING btree (created_at);

CREATE INDEX "Products_categoryId_idx" ON public."Products" USING btree ("categoryId");

CREATE INDEX "Products_categoryId_is_active_idx" ON public."Products" USING btree ("categoryId", is_active);

CREATE INDEX "Products_created_at_idx" ON public."Products" USING btree (created_at);

CREATE INDEX "Products_deleted_at_idx" ON public."Products" USING btree (deleted_at);

CREATE INDEX "Products_is_active_state_idx" ON public."Products" USING btree (is_active, state);

CREATE INDEX "Products_price_idx" ON public."Products" USING btree (price);

CREATE INDEX "Products_title_trgm_idx" ON public."Products" USING gin (title public.gin_trgm_ops);

CREATE INDEX "Sales_created_at_idx" ON public."Sales" USING btree (created_at);

CREATE INDEX "Sales_payment_method_created_at_idx" ON public."Sales" USING btree (payment_method, created_at);

CREATE INDEX "Sales_source_created_at_idx" ON public."Sales" USING btree (source, created_at);

CREATE INDEX "Sales_userId_idx" ON public."Sales" USING btree ("userId");

CREATE INDEX "User_created_at_idx" ON public."User" USING btree (created_at);

CREATE UNIQUE INDEX "User_email_key" ON public."User" USING btree (email);

CREATE INDEX "User_is_active_idx" ON public."User" USING btree (is_active);

CREATE INDEX "User_role_idx" ON public."User" USING btree (role);

CREATE UNIQUE INDEX "WhatsAppAlbumBuffer_phone_albumId_key" ON public."WhatsAppAlbumBuffer" USING btree (phone, "albumId");

CREATE INDEX "WhatsAppSession_lastActivity_idx" ON public."WhatsAppSession" USING btree ("lastActivity");

CREATE INDEX "WhatsAppSession_userId_idx" ON public."WhatsAppSession" USING btree ("userId");

CREATE INDEX "_ProductsToSales_B_index" ON public."_ProductsToSales" USING btree ("B");

ALTER TABLE ONLY public."BusinessBankData"
    ADD CONSTRAINT "BusinessBankData_businessId_fkey" FOREIGN KEY ("businessId") REFERENCES public."BusinessData"(id) ON UPDATE CASCADE ON DELETE CASCADE;

ALTER TABLE ONLY public."Cart"
    ADD CONSTRAINT "Cart_userId_fkey" FOREIGN KEY ("userId") REFERENCES public."User"(id) ON UPDATE CASCADE ON DELETE CASCADE;

ALTER TABLE ONLY public."Ciclo"
    ADD CONSTRAINT "Ciclo_cuentaId_fkey" FOREIGN KEY ("cuentaId") REFERENCES public."CuentaCorriente"(id) ON UPDATE CASCADE ON DELETE CASCADE;

ALTER TABLE ONLY public."CuentaCorriente"
    ADD CONSTRAINT "CuentaCorriente_clienteId_fkey" FOREIGN KEY ("clienteId") REFERENCES public."ClienteCC"(id) ON UPDATE CASCADE ON DELETE CASCADE;

ALTER TABLE ONLY public."DeudaCC"
    ADD CONSTRAINT "DeudaCC_cicloId_fkey" FOREIGN KEY ("cicloId") REFERENCES public."Ciclo"(id) ON UPDATE CASCADE ON DELETE CASCADE;

ALTER TABLE ONLY public."Egresos"
    ADD CONSTRAINT "Egresos_categoryId_fkey" FOREIGN KEY ("categoryId") REFERENCES public."EgresosCategories"(id) ON UPDATE CASCADE ON DELETE RESTRICT;

ALTER TABLE ONLY public."Egresos"
    ADD CONSTRAINT "Egresos_userId_fkey" FOREIGN KEY ("userId") REFERENCES public."User"(id) ON UPDATE CASCADE ON DELETE SET NULL;

ALTER TABLE ONLY public."OrderItems"
    ADD CONSTRAINT "OrderItems_cartId_fkey" FOREIGN KEY ("cartId") REFERENCES public."Cart"(id) ON UPDATE CASCADE ON DELETE CASCADE;

ALTER TABLE ONLY public."OrderItems"
    ADD CONSTRAINT "OrderItems_productId_fkey" FOREIGN KEY ("productId") REFERENCES public."Products"(id) ON UPDATE CASCADE ON DELETE RESTRICT;

ALTER TABLE ONLY public."Orders"
    ADD CONSTRAINT "Orders_saleId_fkey" FOREIGN KEY ("saleId") REFERENCES public."Sales"(id) ON UPDATE CASCADE ON DELETE SET NULL;

ALTER TABLE ONLY public."Orders"
    ADD CONSTRAINT "Orders_userId_fkey" FOREIGN KEY ("userId") REFERENCES public."User"(id) ON UPDATE CASCADE ON DELETE SET NULL;

ALTER TABLE ONLY public."PagoCC"
    ADD CONSTRAINT "PagoCC_cicloId_fkey" FOREIGN KEY ("cicloId") REFERENCES public."Ciclo"(id) ON UPDATE CASCADE ON DELETE CASCADE;

ALTER TABLE ONLY public."PasswordResetToken"
    ADD CONSTRAINT "PasswordResetToken_userId_fkey" FOREIGN KEY ("userId") REFERENCES public."User"(id) ON UPDATE CASCADE ON DELETE CASCADE;

ALTER TABLE ONLY public."Products"
    ADD CONSTRAINT "Products_categoryId_fkey" FOREIGN KEY ("categoryId") REFERENCES public."Categories"(id) ON UPDATE CASCADE ON DELETE SET NULL;

ALTER TABLE ONLY public."Sales"
    ADD CONSTRAINT "Sales_userId_fkey" FOREIGN KEY ("userId") REFERENCES public."User"(id) ON UPDATE CASCADE ON DELETE SET NULL;

ALTER TABLE ONLY public."WhatsAppSession"
    ADD CONSTRAINT "WhatsAppSession_userId_fkey" FOREIGN KEY ("userId") REFERENCES public."User"(id) ON UPDATE CASCADE ON DELETE RESTRICT;

ALTER TABLE ONLY public."_ProductsToSales"
    ADD CONSTRAINT "_ProductsToSales_A_fkey" FOREIGN KEY ("A") REFERENCES public."Products"(id) ON UPDATE CASCADE ON DELETE CASCADE;

ALTER TABLE ONLY public."_ProductsToSales"
    ADD CONSTRAINT "_ProductsToSales_B_fkey" FOREIGN KEY ("B") REFERENCES public."Sales"(id) ON UPDATE CASCADE ON DELETE CASCADE;

