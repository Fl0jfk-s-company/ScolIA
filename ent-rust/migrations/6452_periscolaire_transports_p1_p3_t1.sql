-- Socle 43, lots P1 à P3 et T1 : lien de la séance avec l'appel de l'assiduité (socle 12) et avis de transport.
-- Aucune donnée nominative dans l'avis : nature codée, minutes de retard, jour ; les familles sont prévenues par
-- notification (socle 8), jamais avec un texte libre.

ALTER TABLE public.ent_per_seance ADD COLUMN IF NOT EXISTS appel_id UUID;

CREATE TABLE IF NOT EXISTS public.ent_transport_avis (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ligne_id UUID NOT NULL,
    arret_id UUID,
    jour DATE NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('annulee', 'retard', 'greve', 'intemperies', 'deviation')),
    retard_minutes SMALLINT CHECK (retard_minutes IS NULL OR retard_minutes BETWEEN 1 AND 480),
    familles_prevenues INTEGER NOT NULL DEFAULT 0 CHECK (familles_prevenues >= 0),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_transport_avis_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_transport_avis_jour_uq UNIQUE NULLS NOT DISTINCT (etablissement_id, ligne_id, jour, nature, arret_id, retard_minutes),
    CONSTRAINT ent_transport_avis_retard_chk CHECK ((nature = 'retard') = (retard_minutes IS NOT NULL)),
    CONSTRAINT ent_transport_avis_ligne_fk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_transport_ligne (etablissement_id, id),
    CONSTRAINT ent_transport_avis_arret_fk FOREIGN KEY (etablissement_id, arret_id)
        REFERENCES public.ent_transport_arret (etablissement_id, id)
);

CREATE OR REPLACE FUNCTION public.ent_transport_avis_fige() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_transport_avis : un avis envoyé ne se modifie ni ne se supprime' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_transport_avis_fige_trg ON public.ent_transport_avis;
CREATE TRIGGER ent_transport_avis_fige_trg BEFORE UPDATE OR DELETE ON public.ent_transport_avis
    FOR EACH ROW EXECUTE FUNCTION public.ent_transport_avis_fige();

SELECT public.ent_rls_poser(ARRAY['ent_transport_avis']);
