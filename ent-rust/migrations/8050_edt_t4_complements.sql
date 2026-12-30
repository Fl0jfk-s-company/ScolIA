-- 8050 — Socle 10 (emploi du temps), lot T4, compléments : écran du hall (EDT-217, R-E26), accusé d'un changement
-- de dernière minute (EDT-238) et journal des lectures de présence d'un personnel (R-E37).
-- Additive, rejouable. Aucune colonne JSON ni tableau.

-- Écran du hall : lien à jeton révocable. Seule l'empreinte SHA-256 du jeton est en base.
CREATE TABLE IF NOT EXISTS ent_edt_affichage_jeton (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 80),
    empreinte TEXT NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoque_le TIMESTAMPTZ,
    CONSTRAINT ent_edt_affichage_jeton_empreinte_uq UNIQUE (etablissement_id, empreinte)
);

-- « J'ai vu » d'un changement de moins de 24 h, et alerte de la vie scolaire une heure avant (une seule fois).
CREATE TABLE IF NOT EXISTS ent_edt_accuse (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    modification_id UUID NOT NULL,
    agent_user_id UUID NOT NULL,
    vu_le TIMESTAMPTZ,
    alerte_le TIMESTAMPTZ,
    PRIMARY KEY (etablissement_id, modification_id, agent_user_id)
);

-- Présence oui/non d'un personnel : lecture unitaire journalisée, en ajout seul.
CREATE TABLE IF NOT EXISTS ent_edt_presence_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lecteur_user_id UUID NOT NULL,
    agent_user_id UUID NOT NULL,
    disponible BOOLEAN NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_edt_presence_journal_lecteur_idx
    ON ent_edt_presence_journal (etablissement_id, lecteur_user_id, le DESC);

CREATE OR REPLACE FUNCTION ent_edt_presence_journal_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_edt_presence_journal est en ajout seul (% interdit)', TG_OP USING ERRCODE = '23514';
END
$$;

DROP TRIGGER IF EXISTS ent_edt_presence_journal_ajout_seul_tg ON ent_edt_presence_journal;
CREATE TRIGGER ent_edt_presence_journal_ajout_seul_tg BEFORE UPDATE OR DELETE ON ent_edt_presence_journal
    FOR EACH ROW EXECUTE FUNCTION ent_edt_presence_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_edt_affichage_jeton', 'ent_edt_accuse', 'ent_edt_presence_journal']);
