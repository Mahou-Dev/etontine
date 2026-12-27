-- E-Tontine Sénégal — schéma initial.
-- Tous les montants sont des entiers en francs CFA (XOF n'a pas de sous-unité).

-- ───────────── Identité & utilisateurs ─────────────
CREATE TABLE users (
    id              uuid PRIMARY KEY,
    phone           text NOT NULL UNIQUE CHECK (phone ~ '^\+221(70|71|75|76|77|78)[0-9]{7}$'),
    full_name       text NOT NULL CHECK (char_length(full_name) BETWEEN 2 AND 80),
    city            text CHECK (char_length(city) <= 80),
    pin_hash        text NOT NULL,
    role            text NOT NULL DEFAULT 'user' CHECK (role IN ('user','arbiter','admin')),
    status          text NOT NULL DEFAULT 'active' CHECK (status IN ('active','suspended','deactivated')),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);

-- Essais de code secret, par numéro (inscrit ou non) et par type d'appareil.
CREATE TABLE login_throttle (
    key          text PRIMARY KEY,
    failures     int NOT NULL DEFAULT 0,
    locked_until timestamptz
);

CREATE TABLE otp_codes (
    id          uuid PRIMARY KEY,
    phone       text NOT NULL,
    purpose     text NOT NULL CHECK (purpose IN ('register','device','recovery')),
    code_mac    text NOT NULL,
    requester   text NOT NULL,
    attempts    int NOT NULL DEFAULT 0,
    expires_at  timestamptz NOT NULL,
    consumed_at timestamptz,
    used_at     timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX otp_codes_lookup ON otp_codes (phone, purpose, created_at DESC);

CREATE TABLE devices (
    id           uuid PRIMARY KEY,
    user_id      uuid NOT NULL REFERENCES users(id),
    device_uid   text NOT NULL,
    name         text NOT NULL,
    platform     text NOT NULL,
    push_token   text,
    trusted      boolean NOT NULL DEFAULT true,
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    created_at   timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, device_uid)
);

CREATE TABLE sessions (
    id            uuid PRIMARY KEY,
    user_id       uuid NOT NULL REFERENCES users(id),
    device_id     uuid NOT NULL REFERENCES devices(id),
    refresh_hash  text NOT NULL,
    expires_at    timestamptz NOT NULL,
    revoked_at    timestamptz,
    revoke_reason text,
    last_used_at  timestamptz NOT NULL DEFAULT now(),
    created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX sessions_user ON sessions (user_id) WHERE revoked_at IS NULL;

-- ───────────── Tontines, adhésions, cycles ─────────────
CREATE TABLE tontines (
    id                  uuid PRIMARY KEY,
    organizer_id        uuid NOT NULL REFERENCES users(id),
    name                text NOT NULL CHECK (char_length(name) BETWEEN 3 AND 80),
    description         text NOT NULL DEFAULT '' CHECK (char_length(description) <= 1000),
    category            text NOT NULL CHECK (category IN ('famille','association','professionnel','communaute')),
    visibility          text NOT NULL CHECK (visibility IN ('private','public')),
    contribution_amount bigint NOT NULL CHECK (contribution_amount BETWEEN 500 AND 10000000),
    frequency           text NOT NULL CHECK (frequency IN ('weekly','biweekly','monthly')),
    max_members         int NOT NULL CHECK (max_members BETWEEN 2 AND 50),
    start_date          date NOT NULL,
    rules               text NOT NULL DEFAULT '' CHECK (char_length(rules) <= 4000),
    penalty_type        text NOT NULL CHECK (penalty_type IN ('none','fixed','percent')),
    -- fixed : montant XOF ; percent : points de base (500 = 5 %)
    penalty_value       bigint NOT NULL DEFAULT 0 CHECK (penalty_value >= 0),
    grace_days          int NOT NULL DEFAULT 2 CHECK (grace_days BETWEEN 0 AND 30),
    allocation_method   text NOT NULL CHECK (allocation_method IN ('draw','manual','seniority')),
    status              text NOT NULL DEFAULT 'draft'
                        CHECK (status IN ('draft','pending','active','suspended','closed','cancelled')),
    suspended_by_admin  boolean NOT NULL DEFAULT false,
    suspended_at        timestamptz,
    rules_version       int NOT NULL DEFAULT 1,
    draw_commitment     text,
    draw_seed           text,
    created_at          timestamptz NOT NULL DEFAULT now(),
    started_at          timestamptz,
    closed_at           timestamptz,
    CHECK (penalty_type <> 'percent' OR penalty_value <= 5000),
    CHECK (penalty_type <> 'fixed' OR penalty_value <= contribution_amount)
);
CREATE INDEX tontines_explore ON tontines (created_at DESC) WHERE visibility = 'public' AND status = 'pending';

-- La graine du tirage reste secrète jusqu'au démarrage (engagement publié avant).
CREATE TABLE draw_secrets (
    tontine_id uuid PRIMARY KEY REFERENCES tontines(id) ON DELETE CASCADE,
    seed       text NOT NULL
);

CREATE TABLE memberships (
    id                     uuid PRIMARY KEY,
    tontine_id             uuid NOT NULL REFERENCES tontines(id),
    user_id                uuid NOT NULL REFERENCES users(id),
    role                   text NOT NULL DEFAULT 'member' CHECK (role IN ('organizer','member')),
    status                 text NOT NULL CHECK (status IN ('pending','active','rejected','left','removed')),
    accepted_rules_version int NOT NULL,
    payout_position        int,
    joined_at              timestamptz,
    created_at             timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tontine_id, user_id),
    UNIQUE (tontine_id, payout_position)
);
CREATE INDEX memberships_user ON memberships (user_id, status);

CREATE TABLE membership_events (
    id            bigserial PRIMARY KEY,
    membership_id uuid NOT NULL REFERENCES memberships(id),
    tontine_id    uuid NOT NULL REFERENCES tontines(id),
    actor_id      uuid NOT NULL REFERENCES users(id),
    event         text NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE invitations (
    id         uuid PRIMARY KEY,
    tontine_id uuid NOT NULL REFERENCES tontines(id),
    created_by uuid NOT NULL REFERENCES users(id),
    token_hash text NOT NULL UNIQUE,
    max_uses   int NOT NULL CHECK (max_uses BETWEEN 1 AND 100),
    uses       int NOT NULL DEFAULT 0 CHECK (uses <= max_uses),
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE cycles (
    id             uuid PRIMARY KEY,
    tontine_id     uuid NOT NULL REFERENCES tontines(id),
    number         int NOT NULL CHECK (number >= 1),
    due_date       date NOT NULL,
    beneficiary_id uuid NOT NULL REFERENCES memberships(id),
    status         text NOT NULL DEFAULT 'collecting'
                   CHECK (status IN ('collecting','funded','released','paid')),
    released_at    timestamptz,
    paid_at        timestamptz,
    UNIQUE (tontine_id, number),
    UNIQUE (tontine_id, beneficiary_id)
);

CREATE TABLE contributions (
    id            uuid PRIMARY KEY,
    cycle_id      uuid NOT NULL REFERENCES cycles(id),
    tontine_id    uuid NOT NULL REFERENCES tontines(id),
    membership_id uuid NOT NULL REFERENCES memberships(id),
    amount_due    bigint NOT NULL CHECK (amount_due > 0),
    penalty_due   bigint NOT NULL DEFAULT 0 CHECK (penalty_due >= 0),
    status        text NOT NULL DEFAULT 'due' CHECK (status IN ('due','paid')),
    paid_late     boolean,
    paid_at       timestamptz,
    -- Réglée à temps puis remboursée : un nouveau paiement n'est pas pénalisé.
    penalty_exempt boolean NOT NULL DEFAULT false,
    UNIQUE (cycle_id, membership_id),
    CHECK ((status = 'paid') = (paid_at IS NOT NULL))
);
CREATE INDEX contributions_member ON contributions (membership_id, status);

-- ───────────── Paiements ─────────────
CREATE TABLE payments (
    id              uuid PRIMARY KEY,
    contribution_id uuid NOT NULL REFERENCES contributions(id),
    tontine_id      uuid NOT NULL REFERENCES tontines(id),
    user_id         uuid NOT NULL REFERENCES users(id),
    provider        text NOT NULL,
    provider_ref    text NOT NULL UNIQUE,
    idempotency_key text NOT NULL CHECK (char_length(idempotency_key) BETWEEN 8 AND 100),
    amount          bigint NOT NULL CHECK (amount > 0),
    penalty_amount  bigint NOT NULL CHECK (penalty_amount >= 0 AND penalty_amount < amount),
    paid_late       boolean NOT NULL,
    -- Renseigné quand le montant reçu diffère du montant demandé.
    received_amount bigint CHECK (received_amount > 0),
    status          text NOT NULL DEFAULT 'pending'
                    CHECK (status IN ('pending','succeeded','failed','expired','refunded','review')),
    failure_reason  text,
    expires_at      timestamptz NOT NULL,
    confirmed_at    timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, idempotency_key)
);
-- Au plus un paiement en cours et un paiement réussi par cotisation.
CREATE UNIQUE INDEX payments_one_pending ON payments (contribution_id) WHERE status = 'pending';
CREATE UNIQUE INDEX payments_one_success ON payments (contribution_id) WHERE status = 'succeeded';
CREATE INDEX payments_user ON payments (user_id, created_at DESC);

CREATE TABLE payouts (
    id                  uuid PRIMARY KEY,
    cycle_id            uuid NOT NULL REFERENCES cycles(id),
    tontine_id          uuid NOT NULL REFERENCES tontines(id),
    beneficiary_user_id uuid NOT NULL REFERENCES users(id),
    amount              bigint NOT NULL CHECK (amount > 0),
    provider_ref        text NOT NULL UNIQUE,
    status              text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','succeeded','failed')),
    created_at          timestamptz NOT NULL DEFAULT now(),
    confirmed_at        timestamptz
);

CREATE UNIQUE INDEX payouts_one_pending ON payouts (cycle_id) WHERE status = 'pending';

CREATE TABLE webhook_events (
    provider    text NOT NULL,
    event_id    text NOT NULL,
    event_type  text NOT NULL,
    payload     jsonb NOT NULL,
    outcome     text NOT NULL DEFAULT 'received',
    received_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (provider, event_id)
);

-- ───────────── Comptabilité en partie double ─────────────
CREATE TABLE ledger_accounts (
    id         uuid PRIMARY KEY,
    code       text NOT NULL UNIQUE,
    name       text NOT NULL,
    kind       text NOT NULL CHECK (kind IN ('asset','liability')),
    tontine_id uuid REFERENCES tontines(id),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE journal_transactions (
    id          uuid PRIMARY KEY,
    seq         bigserial UNIQUE,
    reference   text NOT NULL UNIQUE,
    tx_type     text NOT NULL CHECK (tx_type IN ('contribution','release','payout','payout_reversal','refund')),
    tontine_id  uuid NOT NULL REFERENCES tontines(id),
    description text NOT NULL,
    reverses_id uuid UNIQUE REFERENCES journal_transactions(id),
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX journal_tontine ON journal_transactions (tontine_id, seq DESC);

CREATE TABLE ledger_entries (
    id             bigserial PRIMARY KEY,
    transaction_id uuid NOT NULL REFERENCES journal_transactions(id),
    account_id     uuid NOT NULL REFERENCES ledger_accounts(id),
    direction      text NOT NULL CHECK (direction IN ('debit','credit')),
    amount         bigint NOT NULL CHECK (amount > 0)
);
CREATE INDEX ledger_entries_account ON ledger_entries (account_id);
CREATE INDEX ledger_entries_tx ON ledger_entries (transaction_id);

-- Équilibre débit = crédit, vérifié au COMMIT : impossible de valider une écriture bancale.
CREATE FUNCTION assert_transaction_balanced() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    tx uuid;
    d  numeric;
    c  numeric;
    n  int;
BEGIN
    IF TG_TABLE_NAME = 'journal_transactions' THEN tx := NEW.id; ELSE tx := NEW.transaction_id; END IF;
    SELECT count(*),
           coalesce(sum(amount) FILTER (WHERE direction = 'debit'), 0),
           coalesce(sum(amount) FILTER (WHERE direction = 'credit'), 0)
      INTO n, d, c FROM ledger_entries WHERE transaction_id = tx;
    IF n < 2 OR d <> c THEN
        RAISE EXCEPTION 'écriture non équilibrée (transaction %, débit %, crédit %)', tx, d, c
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END $$;

CREATE CONSTRAINT TRIGGER journal_balanced AFTER INSERT ON journal_transactions
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION assert_transaction_balanced();
CREATE CONSTRAINT TRIGGER entries_balanced AFTER INSERT ON ledger_entries
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION assert_transaction_balanced();

-- ───────────── Litiges, notifications, audit, administration ─────────────
CREATE TABLE disputes (
    id               uuid PRIMARY KEY,
    tontine_id       uuid NOT NULL REFERENCES tontines(id),
    cycle_id         uuid REFERENCES cycles(id),
    opened_by        uuid NOT NULL REFERENCES users(id),
    against_user_id  uuid REFERENCES users(id),
    kind             text NOT NULL CHECK (kind IN ('payment','beneficiary_order','rules','behaviour','other')),
    title            text NOT NULL CHECK (char_length(title) BETWEEN 3 AND 120),
    description      text NOT NULL CHECK (char_length(description) BETWEEN 10 AND 4000),
    status           text NOT NULL DEFAULT 'open'
                     CHECK (status IN ('open','mediation','arbitration','resolved','rejected')),
    arbiter_id       uuid REFERENCES users(id),
    decision         text,
    fault_confirmed  boolean NOT NULL DEFAULT false,
    blocks_release   boolean NOT NULL DEFAULT true,
    created_at       timestamptz NOT NULL DEFAULT now(),
    resolved_at      timestamptz,
    CHECK (status NOT IN ('resolved','rejected') OR (decision IS NOT NULL AND arbiter_id IS NOT NULL))
);
CREATE INDEX disputes_tontine ON disputes (tontine_id, status);

CREATE TABLE dispute_messages (
    id         uuid PRIMARY KEY,
    dispute_id uuid NOT NULL REFERENCES disputes(id),
    author_id  uuid NOT NULL REFERENCES users(id),
    body       text NOT NULL CHECK (char_length(body) BETWEEN 1 AND 2000),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE dispute_evidence (
    id           uuid PRIMARY KEY,
    dispute_id   uuid NOT NULL REFERENCES disputes(id),
    uploaded_by  uuid NOT NULL REFERENCES users(id),
    filename     text NOT NULL,
    content_type text NOT NULL CHECK (content_type IN ('image/jpeg','image/png','application/pdf')),
    size_bytes   int NOT NULL CHECK (size_bytes BETWEEN 1 AND 5242880),
    sha256       text NOT NULL,
    data         bytea NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE notifications (
    id         uuid PRIMARY KEY,
    user_id    uuid NOT NULL REFERENCES users(id),
    kind       text NOT NULL,
    title      text NOT NULL,
    body       text NOT NULL,
    tontine_id uuid REFERENCES tontines(id),
    dedupe_key text NOT NULL,
    read_at    timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, dedupe_key)
);
CREATE INDEX notifications_user ON notifications (user_id, created_at DESC);

CREATE TABLE reports (
    id          uuid PRIMARY KEY,
    reporter_id uuid NOT NULL REFERENCES users(id),
    tontine_id  uuid NOT NULL REFERENCES tontines(id),
    reason      text NOT NULL CHECK (char_length(reason) BETWEEN 10 AND 1000),
    status      text NOT NULL DEFAULT 'open' CHECK (status IN ('open','closed')),
    resolution  text,
    handled_by  uuid REFERENCES users(id),
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE audit_log (
    id         bigserial PRIMARY KEY,
    actor_id   uuid,
    action     text NOT NULL,
    entity     text NOT NULL,
    entity_id  text,
    metadata   jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX audit_recent ON audit_log (id DESC);

CREATE TABLE platform_settings (
    key   text PRIMARY KEY,
    value bigint NOT NULL
);
INSERT INTO platform_settings (key, value) VALUES
    ('max_contribution_amount', 1000000),
    ('registrations_open', 1);

-- Écritures et journal d'audit : ajout uniquement.
CREATE FUNCTION forbid_mutation() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'la table % est en ajout seul', TG_TABLE_NAME USING ERRCODE = 'restrict_violation';
END $$;

CREATE TRIGGER journal_immutable BEFORE UPDATE OR DELETE ON journal_transactions
    FOR EACH ROW EXECUTE FUNCTION forbid_mutation();
CREATE TRIGGER entries_immutable BEFORE UPDATE OR DELETE ON ledger_entries
    FOR EACH ROW EXECUTE FUNCTION forbid_mutation();
CREATE TRIGGER audit_immutable BEFORE UPDATE OR DELETE ON audit_log
    FOR EACH ROW EXECUTE FUNCTION forbid_mutation();
CREATE TRIGGER journal_no_truncate BEFORE TRUNCATE ON journal_transactions
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_mutation();
CREATE TRIGGER entries_no_truncate BEFORE TRUNCATE ON ledger_entries
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_mutation();
CREATE TRIGGER audit_no_truncate BEFORE TRUNCATE ON audit_log
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_mutation();

-- Une écriture validée est scellée : aucune ligne ne peut lui être ajoutée après coup.
CREATE FUNCTION assert_entry_same_transaction() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM journal_transactions WHERE id = NEW.transaction_id AND created_at = now()) THEN
        RAISE EXCEPTION 'écriture scellée : ajout de ligne interdit' USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER entries_sealed BEFORE INSERT ON ledger_entries
    FOR EACH ROW EXECUTE FUNCTION assert_entry_same_transaction();
