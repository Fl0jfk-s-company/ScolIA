-- 8107 — Socle 49 (paie), RH1 : réglages des garanties, délégation de pouvoir (R-RH49, RHP-274), clé de sécurité remise
-- (RHP-270), revue trimestrielle des consultations (RHP-263), empreinte HMAC des IBAN des salariés (48 R-CG47). Rejouable.

SELECT public.ent_rh_journal_autoriser('reglage_garanties_defini,delegation_pouvoir_enregistree,delegation_pouvoir_revoquee,cle_securite_remise,cle_securite_rendue,revue_consultations_attestee,iban_controle_fournisseurs');

CREATE TABLE IF NOT EXISTS public.ent_rh_garantie_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Signature d'un contrat : délégation de pouvoir toujours exigée (sinon : dès qu'une délégation a été enregistrée).
    delegation_toujours_exigee BOOLEAN NOT NULL DEFAULT false,
    -- L'arrêté d'un mois est refusé sans DPAE attestée pour une entrée du mois (R-RH45).
    arrete_exige_dpae BOOLEAN NOT NULL DEFAULT true,
    modifie_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.ent_rh_delegation_pouvoir (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    delegataire_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    objet TEXT NOT NULL CHECK (objet IN ('contrats', 'ruptures', 'tous')),
    du DATE NOT NULL,
    au DATE NOT NULL,
    piece_ref TEXT NOT NULL CHECK (char_length(btrim(piece_ref)) BETWEEN 3 AND 160),
    enregistre_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    enregistre_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoque_le TIMESTAMPTZ,
    CONSTRAINT ent_rh_delegation_pouvoir_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_delegation_pouvoir_dates_chk CHECK (au >= du)
);

CREATE TABLE IF NOT EXISTS public.ent_rh_cle_securite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (char_length(btrim(numero)) BETWEEN 3 AND 40),
    remise_le DATE NOT NULL,
    rendue_le DATE,
    remise_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_cle_securite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_cle_securite_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_cle_securite_dates_chk CHECK (rendue_le IS NULL OR rendue_le >= remise_le)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_cle_securite_vivante_uq
    ON public.ent_rh_cle_securite (etablissement_id, numero) WHERE rendue_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_rh_revue_consultations (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee INT NOT NULL CHECK (annee BETWEEN 2020 AND 2200),
    trimestre INT NOT NULL CHECK (trimestre BETWEEN 1 AND 4),
    consultations BIGINT NOT NULL CHECK (consultations >= 0),
    commentaire TEXT CHECK (commentaire IS NULL OR char_length(commentaire) BETWEEN 3 AND 500),
    attestee_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    attestee_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_rh_revue_consultations_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_revue_consultations_trimestre_uq UNIQUE (etablissement_id, annee, trimestre)
);

ALTER TABLE public.ent_rh_salarie ADD COLUMN IF NOT EXISTS iban_empreinte TEXT
    CHECK (iban_empreinte IS NULL OR iban_empreinte ~ '^[0-9a-f]{64}$');

-- L'empreinte suit l'IBAN : tout changement l'efface, elle est recalculée au contrôle suivant.
CREATE OR REPLACE FUNCTION public.ent_trg_rh_salarie_iban_empreinte() RETURNS trigger AS $$
BEGIN
    IF NEW.iban_chiffre IS DISTINCT FROM OLD.iban_chiffre THEN
        NEW.iban_empreinte := NULL;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_rh_salarie_iban_empreinte ON public.ent_rh_salarie;
CREATE TRIGGER ent_rh_salarie_iban_empreinte BEFORE UPDATE ON public.ent_rh_salarie
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_salarie_iban_empreinte();

SELECT ent_rls_poser(ARRAY['ent_rh_garantie_reglage', 'ent_rh_delegation_pouvoir', 'ent_rh_cle_securite', 'ent_rh_revue_consultations']);
