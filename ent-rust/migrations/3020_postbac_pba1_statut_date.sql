-- 3020 — Socle 51 (post-bac et apprentissage), lot PBA1 : le statut d'apprenant devient une PÉRIODE DATÉE
-- (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §7, §25 ; R-PBA2, PBA-102 à PBA-105 ; défauts PBD-01 et PBD-02).
-- Un statut est une période `[du, au)` d'un élève, avec sa source ; deux périodes d'un même élève ne se chevauchent jamais
-- (exclusion gist) ; changer de statut FERME la période précédente à la date du fait et en OUVRE une nouvelle ; une période
-- ne se réécrit jamais (seule sa fermeture est possible) ; un changement À VENIR peut être annulé tant qu'il n'a pas pris effet.
-- Le journal est en ajout seul. Additive et rejouable. Les fonctions fixent leur `search_path` (garde T1).

CREATE EXTENSION IF NOT EXISTS btree_gist;

-- ───────────────────────── 1. Périodes de statut ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_eleve_statut (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    scolarisation_id UUID NOT NULL REFERENCES public.ent_eleve_scolarisation (id),
    statut TEXT NOT NULL CHECK (statut IN (
        'scolaire', 'etudiant', 'apprenti', 'apprenti_sans_contrat', 'stagiaire_formation_continue', 'autre')),
    du DATE NOT NULL,
    au DATE,
    source TEXT NOT NULL CHECK (source IN ('inscription', 'contrat', 'rupture', 'decision', 'reprise')),
    source_ref UUID,
    cree_par_user_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_eleve_statut_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_eleve_statut_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_eleve_statut_bornes_chk CHECK (au IS NULL OR au > du),
    -- Un statut reconstitué (reprise) ne se rattache à aucune pièce ; un contrat, une rupture ou une décision citent la leur.
    CONSTRAINT ent_eleve_statut_source_chk CHECK (source_ref IS NULL OR source IN ('contrat', 'rupture', 'decision')),
    CONSTRAINT ent_eleve_statut_chevauchement EXCLUDE USING gist (
        etablissement_id WITH =, eleve_id WITH =, daterange(du, au, '[)') WITH &&)
);
CREATE INDEX IF NOT EXISTS ent_eleve_statut_eleve_idx ON public.ent_eleve_statut (etablissement_id, eleve_id, du);
-- Une seule période ouverte (sans fin) par élève.
CREATE UNIQUE INDEX IF NOT EXISTS ent_eleve_statut_ouvert_uq
    ON public.ent_eleve_statut (etablissement_id, eleve_id) WHERE au IS NULL;

-- ───────────────────────── 2. Journal (ajout seul) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_eleve_statut_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    statut_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    acteur_user_id UUID,
    action TEXT NOT NULL CHECK (action IN ('ouvert', 'change', 'ferme', 'annule', 'reprise', 'refus_reecriture')),
    valeur_avant TEXT,
    valeur_apres TEXT,
    date_effet DATE,
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 500)
);
CREATE INDEX IF NOT EXISTS ent_eleve_statut_journal_eleve_idx
    ON public.ent_eleve_statut_journal (etablissement_id, eleve_id, le);

CREATE OR REPLACE FUNCTION public.ent_trg_eleve_statut_journal_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_eleve_statut_journal_ajout_seul ON public.ent_eleve_statut_journal;
CREATE TRIGGER ent_eleve_statut_journal_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_eleve_statut_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_eleve_statut_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_eleve_statut_journal_sans_truncate ON public.ent_eleve_statut_journal;
CREATE TRIGGER ent_eleve_statut_journal_sans_truncate BEFORE TRUNCATE ON public.ent_eleve_statut_journal
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_eleve_statut_journal_ajout_seul();

-- ───────────────────────── 3. Une période ne se réécrit pas (R-PBA2) ─────────────────────────
-- Seule la fermeture (`au` : NULL → date) est possible. Rouvrir une période (`au` → NULL) n'est permis que pour annuler un
-- changement À VENIR (la fonction de service pose `ent.statut_annulation`). Une période ne se supprime que si elle n'a pas
-- encore pris effet (son début est postérieur au jour de l'établissement).
CREATE OR REPLACE FUNCTION public.ent_trg_eleve_statut_immuable() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.du > public.ent_jour_etablissement(OLD.etablissement_id) THEN
            RETURN OLD;
        END IF;
        RAISE EXCEPTION 'statut d''apprenant : une période échue ou en cours ne se supprime pas (R-PBA2)';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.scolarisation_id IS DISTINCT FROM OLD.scolarisation_id
       OR NEW.statut IS DISTINCT FROM OLD.statut OR NEW.du IS DISTINCT FROM OLD.du
       OR NEW.source IS DISTINCT FROM OLD.source OR NEW.source_ref IS DISTINCT FROM OLD.source_ref
       OR NEW.cree_par_user_id IS DISTINCT FROM OLD.cree_par_user_id OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'statut d''apprenant : une période ne se réécrit pas, seule sa fermeture est possible (R-PBA2)';
    END IF;
    IF NEW.au IS DISTINCT FROM OLD.au THEN
        IF OLD.au IS NOT NULL AND NEW.au IS NULL
           AND coalesce(current_setting('ent.statut_annulation', true), '') = 'on' THEN
            RETURN NEW;
        END IF;
        IF OLD.au IS NULL AND NEW.au IS NOT NULL THEN
            RETURN NEW;
        END IF;
        RAISE EXCEPTION 'statut d''apprenant : la fin d''une période ne se modifie pas (R-PBA2)';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_eleve_statut_immuable ON public.ent_eleve_statut;
CREATE TRIGGER ent_eleve_statut_immuable BEFORE UPDATE OR DELETE ON public.ent_eleve_statut
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_eleve_statut_immuable();

SELECT ent_rls_poser(ARRAY['ent_eleve_statut', 'ent_eleve_statut_journal']);
