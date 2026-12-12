-- 2742 — Socle 37 (orientation), lot OR2 (a) : plan d'orientation de l'année et activités.
-- Réf. : docs/socles/37_ORIENTATION.md §7, §19.1 (ORI-100 à ORI-104), §19.2, §23, R-OR5, R-OR7, R-OR8.
-- Additive et rejouable (E8). E1, E2, E6, E13 comme 2740 ; aucun JSON, tableau ni BYTEA.
-- Écarts assumés : le lieu est un texte (pas de clé vers `ent_salle`, sans clé composée) ; la réservation de l'agenda (19) et la
-- sortie (42) se rattacheront par une migration du lot OR2 (c).

CREATE UNIQUE INDEX IF NOT EXISTS ent_niveau_etab_id_ori_uq ON public.ent_niveau (id, etablissement_id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_classe_etab_id_ori_uq ON public.ent_classe (id, etablissement_id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_groupe_etab_id_ori_uq ON public.ent_groupe (id, etablissement_id);

CREATE TABLE IF NOT EXISTS public.ori_plan (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'publie')),
    publie_le TIMESTAMPTZ,
    publie_par UUID,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_plan_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ori_plan_annee_uq UNIQUE (etablissement_id, annee_id),
    CONSTRAINT ori_plan_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES public.ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ori_plan_publie_ck CHECK ((etat = 'publie') = (publie_le IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS public.ori_plan_niveau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    plan_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    objectifs TEXT CHECK (objectifs IS NULL OR char_length(objectifs) <= 1500),
    demi_journees_prevues SMALLINT NOT NULL DEFAULT 4 CHECK (demi_journees_prevues BETWEEN 0 AND 40),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_plan_niveau_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ori_plan_niveau_uq UNIQUE (etablissement_id, plan_id, niveau_id),
    CONSTRAINT ori_plan_niveau_plan_fk FOREIGN KEY (etablissement_id, plan_id)
        REFERENCES public.ori_plan (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ori_plan_niveau_niveau_fk FOREIGN KEY (niveau_id, etablissement_id)
        REFERENCES public.ent_niveau (id, etablissement_id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ori_activite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    type_id UUID NOT NULL,
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200 AND titre !~ '[\r\n]'),
    description TEXT CHECK (description IS NULL OR char_length(description) <= 3000),
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    lieu TEXT CHECK (lieu IS NULL OR (char_length(btrim(lieu)) BETWEEN 1 AND 300 AND lieu !~ '[\r\n]')),
    capacite INTEGER CHECK (capacite IS NULL OR capacite BETWEEN 1 AND 5000),
    mode_public TEXT NOT NULL DEFAULT 'impose' CHECK (mode_public IN ('impose', 'volontaires')),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'publiee', 'tenue', 'bilan', 'annulee')),
    motif_annulation TEXT CHECK (motif_annulation IS NULL OR (char_length(btrim(motif_annulation)) BETWEEN 1 AND 300 AND motif_annulation !~ '[\r\n]')),
    bilan TEXT CHECK (bilan IS NULL OR char_length(bilan) <= 2000),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_activite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ori_activite_dates_ck CHECK (fin > debut),
    CONSTRAINT ori_activite_annulee_ck CHECK ((etat = 'annulee') = (motif_annulation IS NOT NULL)),
    CONSTRAINT ori_activite_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES public.ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ori_activite_type_fk FOREIGN KEY (etablissement_id, type_id)
        REFERENCES public.ori_type_activite (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ori_activite_annee_idx ON public.ori_activite (etablissement_id, annee_id, debut);

-- Public visé : un niveau, une classe ou un groupe (un seul des trois par ligne).
CREATE TABLE IF NOT EXISTS public.ori_activite_public (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    niveau_id UUID,
    classe_id UUID,
    groupe_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_activite_public_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ori_activite_public_un_seul_ck CHECK (
        (niveau_id IS NOT NULL)::int + (classe_id IS NOT NULL)::int + (groupe_id IS NOT NULL)::int = 1),
    CONSTRAINT ori_activite_public_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ori_activite (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ori_activite_public_niveau_fk FOREIGN KEY (niveau_id, etablissement_id)
        REFERENCES public.ent_niveau (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ori_activite_public_classe_fk FOREIGN KEY (classe_id, etablissement_id)
        REFERENCES public.ent_classe (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ori_activite_public_groupe_fk FOREIGN KEY (groupe_id, etablissement_id)
        REFERENCES public.ent_groupe (id, etablissement_id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ori_activite_public_uq
    ON public.ori_activite_public (etablissement_id, activite_id, COALESCE(niveau_id, classe_id, groupe_id));

CREATE TABLE IF NOT EXISTS public.ori_activite_encadrant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_activite_encadrant_uq UNIQUE (etablissement_id, activite_id, personne_id),
    CONSTRAINT ori_activite_encadrant_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ori_activite (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ori_activite_encadrant_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);

-- Une activité ne s'efface pas une fois publiée : on l'annule avec un motif (R-OR7).
CREATE OR REPLACE FUNCTION public.ori_activite_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.etat <> 'brouillon' THEN
            RAISE EXCEPTION 'ori_activite : une activité publiée ne s''efface pas (annulez-la avec un motif)' USING ERRCODE = '23514';
        END IF;
        RETURN OLD;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id THEN
        RAISE EXCEPTION 'ori_activite : l''année d''une activité ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'annulee' THEN
        RAISE EXCEPTION 'ori_activite : une activité annulée ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.version <> OLD.version + 1 THEN
        RAISE EXCEPTION 'ori_activite : la version monte d''un cran à chaque modification' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ori_activite_garde ON public.ori_activite;
CREATE TRIGGER ori_activite_garde BEFORE UPDATE OR DELETE ON public.ori_activite
    FOR EACH ROW EXECUTE FUNCTION public.ori_activite_garde();

SELECT ent_rls_poser(ARRAY['ori_plan', 'ori_plan_niveau', 'ori_activite', 'ori_activite_public', 'ori_activite_encadrant']);
