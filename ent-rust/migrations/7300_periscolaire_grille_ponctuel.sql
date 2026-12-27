-- 7300 — Socle 43, études et garderie (PS3) : grille hebdomadaire par inscription et présence ponctuelle.
--
-- La grille dit les jours où l'élève reste (NULL = tous les jours de l'activité, comportement antérieur). La présence
-- ponctuelle corrige un seul jour : « reste exceptionnellement » (`present`) ou « ne reste pas » (`absent`). La liste
-- proposée à l'appel s'en déduit. Une ponctuelle ne se supprime pas : on l'annule. Additive et rejouable.

ALTER TABLE public.ent_per_inscription ADD COLUMN IF NOT EXISTS jours_presence SMALLINT[];
ALTER TABLE public.ent_per_inscription DROP CONSTRAINT IF EXISTS ent_per_inscription_jours_chk;
ALTER TABLE public.ent_per_inscription ADD CONSTRAINT ent_per_inscription_jours_chk
    CHECK (jours_presence IS NULL OR (cardinality(jours_presence) BETWEEN 1 AND 7
           AND jours_presence <@ ARRAY[1, 2, 3, 4, 5, 6, 7]::SMALLINT[]));

CREATE TABLE IF NOT EXISTS public.ent_per_ponctuel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seance_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    sens TEXT NOT NULL CHECK (sens IN ('present', 'absent')),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_par UUID,
    annule_le TIMESTAMPTZ,
    CONSTRAINT ent_per_ponctuel_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_ponctuel_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES public.ent_per_seance (etablissement_id, id),
    CONSTRAINT ent_per_ponctuel_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_per_ponctuel_annule_chk CHECK ((annule_le IS NULL) = (annule_par IS NULL))
);
-- Une seule ponctuelle en vigueur par séance et par élève.
CREATE UNIQUE INDEX IF NOT EXISTS ent_per_ponctuel_en_cours_uq
    ON public.ent_per_ponctuel (etablissement_id, seance_id, eleve_id) WHERE annule_le IS NULL;

DROP TRIGGER IF EXISTS ent_per_ponctuel_garde_trg ON public.ent_per_ponctuel;
CREATE TRIGGER ent_per_ponctuel_garde_trg BEFORE DELETE ON public.ent_per_ponctuel FOR EACH ROW EXECUTE FUNCTION public.ent_per_garde();

SELECT public.ent_rls_poser(ARRAY['ent_per_ponctuel']);
