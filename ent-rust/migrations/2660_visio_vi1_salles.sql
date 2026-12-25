-- 2660 — Socle 33 (visio), lot VI1 : salles, sessions, participations, invités, journal, réglages.
--
-- Conception : docs/socles/33_VISIO.md §24, plage 2660–2679. Une salle naît toujours d'un CONTEXTE (R-VI1) :
-- `contexte` + `contexte_id` (une seule référence, unique par établissement), au lieu d'une colonne par contexte :
-- les contextes 16, 23, 46 et la continuité n'ont pas encore de table sur ENT, donc pas de clé étrangère ici.
-- Aucune colonne JSON, aucun tableau, aucun BYTEA. Aucune donnée personnelle dans la salle (R-VI31).
-- Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_visio_reglage (
    etablissement_id           UUID PRIMARY KEY,
    enregistrement_cours_permis BOOLEAN NOT NULL DEFAULT false,   -- R-VI22 : désactivé par défaut
    ouverture_anticipee_min    SMALLINT NOT NULL DEFAULT 10,
    fermeture_tolerance_min    SMALLINT NOT NULL DEFAULT 15,
    retard_seuil_min           SMALLINT NOT NULL DEFAULT 10,
    filigrane                  BOOLEAN NOT NULL DEFAULT true,
    created_at                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_visio_reglage_bornes_chk CHECK (
        ouverture_anticipee_min BETWEEN 0 AND 60 AND fermeture_tolerance_min BETWEEN 0 AND 60
        AND retard_seuil_min BETWEEN 1 AND 60)
);

CREATE TABLE IF NOT EXISTS public.ent_visio_salle (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id      UUID NOT NULL,
    contexte              TEXT NOT NULL,
    contexte_id           UUID NOT NULL,
    cle_media             UUID NOT NULL DEFAULT gen_random_uuid(),   -- nom de salle opaque côté serveur média
    salle_attente         BOOLEAN NOT NULL,
    e2ee                  BOOLEAN NOT NULL DEFAULT false,
    chat_ouvert           BOOLEAN NOT NULL DEFAULT false,
    chat_conserve         BOOLEAN NOT NULL DEFAULT false,
    enregistrement_permis BOOLEAN NOT NULL DEFAULT false,
    etat                  TEXT NOT NULL DEFAULT 'prete',
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_visio_salle_contexte_chk CHECK (contexte IN
        ('seance', 'rdv', 'reunion', 'conseil', 'instance', 'fil', 'permanence', 'continuite')),
    CONSTRAINT ent_visio_salle_etat_chk CHECK (etat IN ('prete', 'ouverte', 'fermee')),
    -- R-VI17 : un chat conservé suppose un chat ouvert ; R-VI22 : pas d'enregistrement permis hors séance et réunion.
    CONSTRAINT ent_visio_salle_chat_chk CHECK (NOT chat_conserve OR chat_ouvert),
    CONSTRAINT ent_visio_salle_enreg_chk CHECK (NOT enregistrement_permis OR contexte IN ('seance', 'reunion')),
    CONSTRAINT ent_visio_salle_contexte_uniq UNIQUE (etablissement_id, contexte, contexte_id),
    CONSTRAINT ent_visio_salle_cle_uniq UNIQUE (cle_media),
    CONSTRAINT ent_visio_salle_etab_id_uniq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_visio_session (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id      UUID NOT NULL,
    salle_id              UUID NOT NULL,
    debut_prevu           TIMESTAMPTZ NOT NULL,
    fin_prevue            TIMESTAMPTZ NOT NULL,
    ouverte_le            TIMESTAMPTZ,
    fermee_le             TIMESTAMPTZ,
    hote_personne_id      UUID NOT NULL,
    motif_fermeture_code  TEXT,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_visio_session_horaire_chk CHECK (fin_prevue > debut_prevu),
    CONSTRAINT ent_visio_session_fermeture_chk CHECK (fermee_le IS NULL OR ouverte_le IS NULL OR fermee_le >= ouverte_le),
    CONSTRAINT ent_visio_session_motif_chk CHECK (motif_fermeture_code IS NULL OR motif_fermeture_code IN
        ('hote', 'horaire', 'dernier_adulte', 'aucun_eleve', 'contexte_annule')),
    CONSTRAINT ent_visio_session_salle_fkey FOREIGN KEY (etablissement_id, salle_id)
        REFERENCES public.ent_visio_salle (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_visio_session_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_visio_session_salle_idx ON public.ent_visio_session (etablissement_id, salle_id, debut_prevu DESC);
-- Une seule session ouverte à la fois par salle.
CREATE UNIQUE INDEX IF NOT EXISTS ent_visio_session_ouverte_uniq
    ON public.ent_visio_session (salle_id) WHERE ouverte_le IS NOT NULL AND fermee_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_visio_invite (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    salle_id           UUID NOT NULL,
    nom_affiche        TEXT NOT NULL,
    adresse_empreinte  TEXT NOT NULL,        -- empreinte de l'adresse, jamais l'adresse (minimisation)
    empreinte_jeton    TEXT NOT NULL,        -- empreinte du code à usage limité, jamais le code (R-VI40)
    role               TEXT NOT NULL,
    expire_le          TIMESTAMPTZ NOT NULL,
    usages_max         SMALLINT NOT NULL DEFAULT 1,
    usages             SMALLINT NOT NULL DEFAULT 0,
    revoque_le         TIMESTAMPTZ,
    invite_par         UUID NOT NULL,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_visio_invite_role_chk CHECK (role IN ('intervenant', 'observateur')),
    CONSTRAINT ent_visio_invite_usages_chk CHECK (usages_max BETWEEN 1 AND 10 AND usages BETWEEN 0 AND usages_max),
    CONSTRAINT ent_visio_invite_nom_chk CHECK (char_length(nom_affiche) BETWEEN 1 AND 80),
    CONSTRAINT ent_visio_invite_salle_fkey FOREIGN KEY (etablissement_id, salle_id)
        REFERENCES public.ent_visio_salle (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_visio_invite_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_visio_invite_salle_idx ON public.ent_visio_invite (etablissement_id, salle_id);

CREATE TABLE IF NOT EXISTS public.ent_visio_participation (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    session_id        UUID NOT NULL,
    personne_id       UUID,
    invite_id         UUID,
    role              TEXT NOT NULL,
    entree_le         TIMESTAMPTZ NOT NULL,
    sortie_le         TIMESTAMPTZ,
    deconnexions      INTEGER NOT NULL DEFAULT 0,
    admis_par         UUID,
    exclu_par         UUID,
    exclu_motif_code  TEXT,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_visio_participation_role_chk CHECK (role IN ('hote', 'cohote', 'intervenant', 'participant', 'observateur')),
    CONSTRAINT ent_visio_participation_qui_chk CHECK ((personne_id IS NOT NULL) <> (invite_id IS NOT NULL)),
    CONSTRAINT ent_visio_participation_sortie_chk CHECK (sortie_le IS NULL OR sortie_le >= entree_le),
    CONSTRAINT ent_visio_participation_decon_chk CHECK (deconnexions >= 0),
    CONSTRAINT ent_visio_participation_motif_chk CHECK (exclu_motif_code IS NULL OR exclu_motif_code IN
        ('comportement', 'intrus', 'signalement', 'autre')),
    CONSTRAINT ent_visio_participation_session_fkey FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_visio_session (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_visio_participation_invite_fkey FOREIGN KEY (etablissement_id, invite_id)
        REFERENCES public.ent_visio_invite (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_visio_participation_session_idx ON public.ent_visio_participation (etablissement_id, session_id);
CREATE INDEX IF NOT EXISTS ent_visio_participation_personne_idx
    ON public.ent_visio_participation (etablissement_id, personne_id, entree_le DESC) WHERE personne_id IS NOT NULL;

-- Journal de sécurité : ajout seul (R-VI25, R-VI41 : seuls les événements anormaux, sans contenu).
CREATE TABLE IF NOT EXISTS public.ent_visio_journal (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    salle_id           UUID,
    session_id         UUID,
    acteur_personne_id UUID,
    action_code        TEXT NOT NULL,
    le                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_visio_journal_action_chk CHECK (action_code IN
        ('salle_creee', 'session_ouverte', 'session_fermee', 'entree', 'sortie', 'admission', 'exclusion',
         'signalement', 'double_connexion', 'invitation', 'invitation_revoquee', 'jeton_refuse'))
);
CREATE INDEX IF NOT EXISTS ent_visio_journal_idx ON public.ent_visio_journal (etablissement_id, le DESC);

CREATE OR REPLACE FUNCTION public.ent_trg_visio_journal_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'journal de la visio : ajout seul' USING ERRCODE = 'check_violation';
END
$$;

DROP TRIGGER IF EXISTS ent_visio_journal_ajout_seul ON public.ent_visio_journal;
CREATE TRIGGER ent_visio_journal_ajout_seul
    BEFORE UPDATE OR DELETE ON public.ent_visio_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_visio_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_visio_reglage', 'ent_visio_salle', 'ent_visio_session', 'ent_visio_invite',
                           'ent_visio_participation', 'ent_visio_journal']);
