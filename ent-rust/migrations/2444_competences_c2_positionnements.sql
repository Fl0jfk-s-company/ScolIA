-- 2444 — Socle 22, lot C2 (première partie) : positionnements historisés (`22_COMPETENCES.md` §21, §7.2, §18 : R-C1, R-C5, R-C6,
-- R-C17). Un positionnement est un JUGEMENT DATÉ d'un professeur sur un élément du référentiel : il ne s'écrase ni ne se
-- supprime. Chaque changement conserve l'ancienne valeur (déclencheur), une annulation est un état daté avec un motif codé.
-- Cette migration ne porte que la source « observation » ; les sources « évaluation », « import », « reprise » et « PFMP »
-- viendront avec leurs lots. Aucun statut n'est converti en niveau : « absent » et « dispensé » ne se saisissent pas ici (ils
-- viennent du résultat de l'évaluation du socle 21). Additive et rejouable ; RLS posée ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.cmp_positionnement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    element_id UUID NOT NULL,
    date_positionnement DATE NOT NULL,
    niveau_id UUID REFERENCES public.ref_cmp_echelle_niveau (id),
    statut TEXT NOT NULL CHECK (statut IN ('positionne', 'non_evalue', 'absent', 'dispense', 'non_evaluable')),
    source TEXT NOT NULL CHECK (source IN ('observation', 'evaluation', 'import', 'reprise', 'pfmp')),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    auteur_user_id UUID NOT NULL,
    publie_le TIMESTAMPTZ,
    annule_le TIMESTAMPTZ,
    annule_par UUID,
    motif_annulation_code TEXT CHECK (motif_annulation_code IS NULL OR motif_annulation_code IN ('erreur_saisie', 'mauvais_eleve', 'mauvais_element', 'autre')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_positionnement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_positionnement_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cmp_positionnement_element_fk FOREIGN KEY (etablissement_id, element_id)
        REFERENCES public.cmp_element (etablissement_id, id) ON DELETE RESTRICT,
    -- Un niveau si et seulement si « positionné » : aucun statut n'est converti en niveau (R-C5).
    CONSTRAINT cmp_positionnement_niveau_chk CHECK ((statut = 'positionne') = (niveau_id IS NOT NULL)),
    CONSTRAINT cmp_positionnement_annule_chk CHECK (
        (annule_le IS NULL) = (annule_par IS NULL) AND (annule_le IS NULL) = (motif_annulation_code IS NULL))
);
-- Une observation vivante par (élève, élément, date, auteur) : la corriger crée une version, pas une seconde ligne.
CREATE UNIQUE INDEX IF NOT EXISTS cmp_positionnement_observation_uq
    ON public.cmp_positionnement (etablissement_id, eleve_id, element_id, date_positionnement, auteur_user_id)
    WHERE source = 'observation' AND annule_le IS NULL;
CREATE INDEX IF NOT EXISTS cmp_positionnement_eleve_idx
    ON public.cmp_positionnement (etablissement_id, eleve_id, date_positionnement DESC);
CREATE INDEX IF NOT EXISTS cmp_positionnement_element_idx
    ON public.cmp_positionnement (etablissement_id, element_id);

-- Historique en ajout seul : l'ancienne valeur de chaque ligne au moment où elle change (R-C1).
CREATE TABLE IF NOT EXISTS public.cmp_positionnement_historique (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    positionnement_id UUID NOT NULL,
    version INTEGER NOT NULL,
    niveau_id UUID,
    statut TEXT NOT NULL,
    auteur_user_id UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL,
    remplace_par_user_id UUID,
    remplace_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_positionnement_historique_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_positionnement_historique_pos_fk FOREIGN KEY (etablissement_id, positionnement_id)
        REFERENCES public.cmp_positionnement (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS cmp_positionnement_historique_idx
    ON public.cmp_positionnement_historique (etablissement_id, positionnement_id, version);
DROP TRIGGER IF EXISTS cmp_positionnement_historique_garde ON public.cmp_positionnement_historique;
CREATE TRIGGER cmp_positionnement_historique_garde BEFORE UPDATE OR DELETE ON public.cmp_positionnement_historique
    FOR EACH ROW EXECUTE FUNCTION public.cmp_ajout_seul();

CREATE OR REPLACE FUNCTION public.cmp_positionnement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cmp_positionnement : un positionnement ne se supprime pas, il s''annule (R-C1)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.element_id IS DISTINCT FROM OLD.element_id
       OR NEW.date_positionnement IS DISTINCT FROM OLD.date_positionnement OR NEW.source IS DISTINCT FROM OLD.source
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'cmp_positionnement : l''élève, l''élément, la date et la source ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.annule_le IS NOT NULL THEN
        RAISE EXCEPTION 'cmp_positionnement : un positionnement annulé ne change plus' USING ERRCODE = '23514';
    END IF;
    IF OLD.publie_le IS NOT NULL AND NEW.publie_le IS DISTINCT FROM OLD.publie_le THEN
        RAISE EXCEPTION 'cmp_positionnement : une publication ne se retire pas par cette voie' USING ERRCODE = '23514';
    END IF;
    IF NEW.version < OLD.version THEN
        RAISE EXCEPTION 'cmp_positionnement : la version ne recule pas' USING ERRCODE = '23514';
    END IF;
    -- Copie de l'ancienne valeur quand le jugement change (niveau, statut ou auteur) ou quand le positionnement s'annule.
    IF NEW.niveau_id IS DISTINCT FROM OLD.niveau_id OR NEW.statut IS DISTINCT FROM OLD.statut
       OR NEW.auteur_user_id IS DISTINCT FROM OLD.auteur_user_id OR NEW.annule_le IS DISTINCT FROM OLD.annule_le THEN
        INSERT INTO public.cmp_positionnement_historique (
            etablissement_id, positionnement_id, version, niveau_id, statut, auteur_user_id, saisi_le, remplace_par_user_id
        ) VALUES (
            OLD.etablissement_id, OLD.id, OLD.version, OLD.niveau_id, OLD.statut, OLD.auteur_user_id, OLD.modifie_le,
            COALESCE(NEW.annule_par, NEW.auteur_user_id)
        );
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_positionnement_garde ON public.cmp_positionnement;
CREATE TRIGGER cmp_positionnement_garde BEFORE UPDATE OR DELETE ON public.cmp_positionnement
    FOR EACH ROW EXECUTE FUNCTION public.cmp_positionnement_garde();

SELECT ent_rls_poser(ARRAY['cmp_positionnement', 'cmp_positionnement_historique']);
