-- 2446 — Socle 22, lot C3a : synthèses de période (`22_COMPETENCES.md` §7.3, §8.1, §17.3 CMP-140 à CMP-142, CMP-148 ; R-C1).
-- Une synthèse est le niveau RETENU par le professeur pour (élève, enseignement, période) : validé à partir d'une proposition
-- calculée par une règle déterministe (jamais une valeur enregistrée par défaut), ou choisi librement. Elle ne s'écrase pas :
-- chaque changement conserve l'ancienne valeur (déclencheur). Aucun statut n'est converti en niveau. Additive, rejouable, RLS.

CREATE TABLE IF NOT EXISTS public.cmp_synthese (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    matiere_id UUID NOT NULL,
    periode_id UUID NOT NULL,
    statut TEXT NOT NULL CHECK (statut IN ('valide', 'non_evalue', 'non_evalue_prof_absent')),
    niveau_id UUID REFERENCES public.ref_cmp_echelle_niveau (id),
    -- La proposition au moment de la validation (rang, ou vide si « pas assez d'éléments »), pour mesurer les écarts.
    proposition_rang SMALLINT,
    ecart_motive BOOLEAN NOT NULL DEFAULT false,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_synthese_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_synthese_cle_uq UNIQUE (etablissement_id, eleve_id, matiere_id, periode_id),
    CONSTRAINT cmp_synthese_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    -- Un niveau si et seulement si « validé » : un statut n'est jamais converti en niveau (R-C5).
    CONSTRAINT cmp_synthese_matiere_fk FOREIGN KEY (etablissement_id, matiere_id)
        REFERENCES public.ent_matiere (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cmp_synthese_periode_fk FOREIGN KEY (periode_id)
        REFERENCES public.ent_note_periode (id) ON DELETE RESTRICT,
    CONSTRAINT cmp_synthese_niveau_chk CHECK ((statut = 'valide') = (niveau_id IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS cmp_synthese_periode_idx ON public.cmp_synthese (etablissement_id, periode_id, matiere_id);

CREATE TABLE IF NOT EXISTS public.cmp_synthese_historique (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    synthese_id UUID NOT NULL,
    version INTEGER NOT NULL,
    statut TEXT NOT NULL,
    niveau_id UUID,
    auteur_user_id UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL,
    remplace_par_user_id UUID NOT NULL,
    remplace_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_synthese_historique_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_synthese_historique_syn_fk FOREIGN KEY (etablissement_id, synthese_id)
        REFERENCES public.cmp_synthese (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS cmp_synthese_historique_idx ON public.cmp_synthese_historique (etablissement_id, synthese_id, version);
DROP TRIGGER IF EXISTS cmp_synthese_historique_garde ON public.cmp_synthese_historique;
CREATE TRIGGER cmp_synthese_historique_garde BEFORE UPDATE OR DELETE ON public.cmp_synthese_historique
    FOR EACH ROW EXECUTE FUNCTION public.cmp_ajout_seul();

CREATE OR REPLACE FUNCTION public.cmp_synthese_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cmp_synthese : une synthèse ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.matiere_id IS DISTINCT FROM OLD.matiere_id
       OR NEW.periode_id IS DISTINCT FROM OLD.periode_id OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'cmp_synthese : l''élève, l''enseignement et la période ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.version < OLD.version THEN
        RAISE EXCEPTION 'cmp_synthese : la version ne recule pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.niveau_id IS DISTINCT FROM OLD.niveau_id OR NEW.statut IS DISTINCT FROM OLD.statut
       OR NEW.auteur_user_id IS DISTINCT FROM OLD.auteur_user_id THEN
        INSERT INTO public.cmp_synthese_historique (
            etablissement_id, synthese_id, version, statut, niveau_id, auteur_user_id, saisi_le, remplace_par_user_id
        ) VALUES (OLD.etablissement_id, OLD.id, OLD.version, OLD.statut, OLD.niveau_id, OLD.auteur_user_id, OLD.modifie_le, NEW.auteur_user_id);
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_synthese_garde ON public.cmp_synthese;
CREATE TRIGGER cmp_synthese_garde BEFORE UPDATE OR DELETE ON public.cmp_synthese
    FOR EACH ROW EXECUTE FUNCTION public.cmp_synthese_garde();

SELECT ent_rls_poser(ARRAY['cmp_synthese', 'cmp_synthese_historique']);
