-- 457 — Socle 10 (emploi du temps), lot T13 : demandes des professeurs (docs/socles/10_EMPLOI_DU_TEMPS.md §13, EDT-180 à EDT-185,
-- CL-59, S-80, Q-EDT13).
--
-- * `ent_edt_demande` : un professeur DEMANDE (il ne modifie pas) : déplacer une séance, échanger une séance avec un collègue,
--   changer de salle, ajouter un rattrapage. Colonnes typées par nature (pas de JSON, D-036). États : `en_attente_collegue`
--   (échange seulement), `en_attente_adjoint`, `acceptee`, `refusee`, `annulee`. Une demande refusée, annulée ou refusée par le
--   collègue ne change RIEN à l'emploi du temps. Une demande n'est jamais supprimée.
-- * `ent_edt_demande_journal` : transitions, en AJOUT SEUL, sans le texte libre.
-- * `ent_edt_demande_reglage` : l'interrupteur unique de S-80 (« changements de salle sans conflit acceptés seuls »).
-- Additive, rejouable (E8). RLS d'établissement posée ici (la fonction `ent_rls_poser` est déjà définie à cette place de la liste).

CREATE TABLE IF NOT EXISTS ent_edt_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('deplacement', 'echange', 'salle', 'rattrapage')),
    demandeur_user_id UUID NOT NULL,
    -- Séance concernée (pour un rattrapage : la séance à rattraper).
    seance_id UUID NOT NULL,
    nouveau_jour DATE,
    heure_debut TIME,
    heure_fin TIME,
    lieu_id UUID,
    -- Échange : le collègue et sa séance.
    collegue_user_id UUID,
    collegue_seance_id UUID,
    collegue_accepte BOOLEAN,
    collegue_repond_le TIMESTAMPTZ,
    raison TEXT CHECK (raison IS NULL OR char_length(raison) <= 300),
    etat TEXT NOT NULL CHECK (etat IN ('en_attente_collegue', 'en_attente_adjoint', 'acceptee', 'refusee', 'annulee')),
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    decision_motif TEXT CHECK (decision_motif IS NULL OR char_length(decision_motif) <= 300),
    auto BOOLEAN NOT NULL DEFAULT false,
    modification_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_edt_demande_seance_fk FOREIGN KEY (seance_id, etablissement_id)
        REFERENCES ent_edt_seance (id, etablissement_id),
    CONSTRAINT ent_edt_demande_collegue_seance_fk FOREIGN KEY (collegue_seance_id, etablissement_id)
        REFERENCES ent_edt_seance (id, etablissement_id),
    CONSTRAINT ent_edt_demande_forme_chk CHECK (
        CASE nature
            WHEN 'deplacement' THEN nouveau_jour IS NOT NULL AND heure_debut IS NOT NULL AND heure_fin > heure_debut
                AND collegue_user_id IS NULL AND collegue_seance_id IS NULL
            WHEN 'rattrapage' THEN nouveau_jour IS NOT NULL AND heure_debut IS NOT NULL AND heure_fin > heure_debut
                AND collegue_user_id IS NULL AND collegue_seance_id IS NULL
            WHEN 'salle' THEN lieu_id IS NOT NULL AND collegue_user_id IS NULL AND collegue_seance_id IS NULL
                AND nouveau_jour IS NULL
            WHEN 'echange' THEN collegue_user_id IS NOT NULL AND collegue_seance_id IS NOT NULL
                AND collegue_user_id <> demandeur_user_id AND collegue_seance_id <> seance_id
        END),
    CONSTRAINT ent_edt_demande_etat_chk CHECK (
        etat <> 'en_attente_collegue' OR (nature = 'echange' AND collegue_accepte IS NULL)),
    -- Décidée (acceptée ou refusée, par l'adjoint, par le collègue ou par l'auto-acceptation) : qui et quand, ou rien.
    CONSTRAINT ent_edt_demande_decision_chk CHECK (
        (etat IN ('acceptee', 'refusee')) = (decide_le IS NOT NULL AND decide_par IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_edt_demande_demandeur_idx ON ent_edt_demande (etablissement_id, demandeur_user_id, cree_le);
CREATE INDEX IF NOT EXISTS ent_edt_demande_collegue_idx ON ent_edt_demande (etablissement_id, collegue_user_id)
    WHERE collegue_user_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_edt_demande_etat_idx ON ent_edt_demande (etablissement_id, etat);
-- Une seule demande vivante par séance et par nature : deux clics = une demande.
CREATE UNIQUE INDEX IF NOT EXISTS ent_edt_demande_vivante_uq
    ON ent_edt_demande (etablissement_id, seance_id, nature) WHERE etat IN ('en_attente_collegue', 'en_attente_adjoint');

CREATE TABLE IF NOT EXISTS ent_edt_demande_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    evenement TEXT NOT NULL CHECK (evenement IN (
        'deposee', 'collegue_accepte', 'collegue_refuse', 'acceptee', 'acceptee_auto', 'refusee', 'annulee', 'bloquee')),
    par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_edt_demande_journal_idx ON ent_edt_demande_journal (etablissement_id, demande_id, le);

CREATE OR REPLACE FUNCTION ent_edt_demande_journal_ajout_seul() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'ent_edt_demande_journal est en ajout seul (% interdit)', TG_OP USING ERRCODE = '23514';
END
$$;

DROP TRIGGER IF EXISTS ent_edt_demande_journal_ajout_seul_tg ON ent_edt_demande_journal;
CREATE TRIGGER ent_edt_demande_journal_ajout_seul_tg BEFORE UPDATE OR DELETE ON ent_edt_demande_journal
    FOR EACH ROW EXECUTE FUNCTION ent_edt_demande_journal_ajout_seul();

-- Réglage S-80 : un seul interrupteur par établissement (Q-EDT13 : oui par défaut).
CREATE TABLE IF NOT EXISTS ent_edt_demande_reglage (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salle_auto BOOLEAN NOT NULL DEFAULT true,
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

SELECT ent_rls_poser(ARRAY['ent_edt_demande', 'ent_edt_demande_journal', 'ent_edt_demande_reglage']);
