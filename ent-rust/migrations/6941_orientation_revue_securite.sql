-- 6941 — Socle 23 : suites de la revue de sécurité des fiches de dialogue (R-B23 à R-B27).
-- Une réponse par responsable, notification et date limite par responsable, pièce signée pour le papier, réauthentification
-- par passkey pour les actes engageants. Additive et rejouable.

ALTER TABLE public.orn_campagne ADD COLUMN IF NOT EXISTS passkey_exigee BOOLEAN NOT NULL DEFAULT true;

-- Le formulaire papier signé, rangé au dossier de l'élève.
ALTER TABLE public.orn_depot ADD COLUMN IF NOT EXISTS document_id UUID;

-- ───────────── Une réponse par responsable ; la direction peut constater le silence ─────────────
ALTER TABLE public.orn_reponse_decision DROP CONSTRAINT IF EXISTS orn_reponse_decision_unique_uq;
ALTER TABLE public.orn_reponse_decision ALTER COLUMN repondu_par DROP NOT NULL;
ALTER TABLE public.orn_reponse_decision ADD COLUMN IF NOT EXISTS personne_id UUID;
ALTER TABLE public.orn_reponse_decision ADD COLUMN IF NOT EXISTS mode TEXT NOT NULL DEFAULT 'en_ligne';
ALTER TABLE public.orn_reponse_decision ADD COLUMN IF NOT EXISTS document_id UUID;
ALTER TABLE public.orn_reponse_decision ADD COLUMN IF NOT EXISTS retire_le TIMESTAMPTZ;
ALTER TABLE public.orn_reponse_decision DROP CONSTRAINT IF EXISTS orn_reponse_decision_auteur_chk;
ALTER TABLE public.orn_reponse_decision ADD CONSTRAINT orn_reponse_decision_auteur_chk
    CHECK (num_nonnulls(repondu_par, personne_id) = 1);
ALTER TABLE public.orn_reponse_decision DROP CONSTRAINT IF EXISTS orn_reponse_decision_sens_chk;
ALTER TABLE public.orn_reponse_decision ADD CONSTRAINT orn_reponse_decision_sens_chk
    CHECK (sens IN ('accepte', 'refuse', 'constatee'));
ALTER TABLE public.orn_reponse_decision DROP CONSTRAINT IF EXISTS orn_reponse_decision_mode_chk;
ALTER TABLE public.orn_reponse_decision ADD CONSTRAINT orn_reponse_decision_mode_chk
    CHECK (mode IN ('en_ligne', 'papier', 'constat') AND (mode = 'constat') = (sens = 'constatee'));
ALTER TABLE public.orn_reponse_decision DROP CONSTRAINT IF EXISTS orn_reponse_decision_personne_fk;
ALTER TABLE public.orn_reponse_decision ADD CONSTRAINT orn_reponse_decision_personne_fk
    FOREIGN KEY (etablissement_id, personne_id) REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT;
CREATE UNIQUE INDEX IF NOT EXISTS orn_reponse_decision_compte_uq
    ON public.orn_reponse_decision (etablissement_id, decision_id, repondu_par) WHERE repondu_par IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS orn_reponse_decision_personne_uq
    ON public.orn_reponse_decision (etablissement_id, decision_id, personne_id) WHERE personne_id IS NOT NULL;

-- ───────────── Notification par responsable (R-B23, R-B24) ─────────────
CREATE TABLE IF NOT EXISTS public.orn_notification (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    decision_id UUID NOT NULL,
    user_id UUID REFERENCES public.ent_user (id),
    personne_id UUID,
    mode TEXT NOT NULL,
    notifie_le TIMESTAMPTZ NOT NULL,
    date_limite DATE NOT NULL,
    document_id UUID,
    saisi_par UUID REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_notification_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_notification_decision_fk FOREIGN KEY (etablissement_id, decision_id)
        REFERENCES public.orn_decision (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_notification_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_notification_auteur_chk CHECK (num_nonnulls(user_id, personne_id) = 1),
    CONSTRAINT orn_notification_mode_chk CHECK (mode IN ('ouverture_authentifiee', 'main_propre'))
);
CREATE UNIQUE INDEX IF NOT EXISTS orn_notification_compte_uq
    ON public.orn_notification (etablissement_id, decision_id, user_id) WHERE user_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS orn_notification_personne_uq
    ON public.orn_notification (etablissement_id, decision_id, personne_id) WHERE personne_id IS NOT NULL;

SELECT ent_rls_poser(ARRAY['orn_notification']);

-- ───────────── Nouvelle identification forte (§28 C) ─────────────
-- Un défi WebAuthn par geste : lié à la fiche, à la décision, au geste et au compte ; cinq minutes, un seul usage.
CREATE TABLE IF NOT EXISTS public.orn_defi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    decision_id UUID NOT NULL,
    geste TEXT NOT NULL,
    demande_par UUID NOT NULL REFERENCES public.ent_user (id),
    etat_webauthn TEXT NOT NULL,
    -- L'assertion vérifiée, conservée pour pouvoir la montrer.
    assertion JSONB,
    expire_le TIMESTAMPTZ NOT NULL,
    consomme_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_defi_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_defi_decision_fk FOREIGN KEY (etablissement_id, decision_id)
        REFERENCES public.orn_decision (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_defi_geste_chk CHECK (geste IN ('accepter', 'contester', 'retirer'))
);
SELECT ent_rls_poser(ARRAY['orn_defi']);
