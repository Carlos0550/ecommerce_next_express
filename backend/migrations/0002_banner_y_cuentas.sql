CREATE TABLE public."Banner" (
    id integer DEFAULT 1 NOT NULL,
    config jsonb NOT NULL,
    CONSTRAINT "Banner_pkey" PRIMARY KEY (id),
    CONSTRAINT "Banner_single_row" CHECK (id = 1)
);

CREATE TABLE public."BankAccounts" (
    id text NOT NULL,
    bank_name text NOT NULL,
    account_number text NOT NULL,
    account_holder text NOT NULL,
    alias text,
    cbu text,
    "position" integer NOT NULL,
    CONSTRAINT "BankAccounts_pkey" PRIMARY KEY (id)
);

INSERT INTO public."Banner" (config)
SELECT shown.banner_config
FROM (SELECT banner_config FROM public."BusinessData" ORDER BY id ASC LIMIT 1) shown
WHERE jsonb_typeof(shown.banner_config) = 'object';

INSERT INTO public."BankAccounts" (id, bank_name, account_number, account_holder, alias, cbu, "position")
SELECT k.id, k.bank_name, k.account_number, k.account_holder, k.alias, k.cbu,
       (row_number() OVER (ORDER BY k.id) - 1)::integer
FROM public."BusinessBankData" k
WHERE k."businessId" = (SELECT id FROM public."BusinessData" ORDER BY id ASC LIMIT 1);

DROP TABLE public."BusinessBankData";

DROP TABLE public."BusinessData";
