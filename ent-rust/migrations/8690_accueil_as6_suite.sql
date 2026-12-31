-- Socle 14, AS6 (suite) : visiteur rattaché à une personne connue, ressemblance avec une personne refusée « à
-- vérifier », registre des livraisons.

ALTER TABLE public.ent_accueil_visite ADD COLUMN IF NOT EXISTS visiteur_user_id UUID REFERENCES public.ent_user (id);

-- Le rattachement se fait une fois, sur une visite non anonymisée ; l'anonymisation l'efface avec l'identité.
CREATE OR REPLACE FUNCTION public.ent_accueil_visite_rattachement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.visiteur_user_id IS DISTINCT FROM OLD.visiteur_user_id THEN
        IF NOT (OLD.visiteur_user_id IS NULL AND OLD.anonymise_le IS NULL AND NEW.anonymise_le IS NULL)
           AND NOT (NEW.visiteur_user_id IS NULL AND NEW.anonymise_le IS NOT NULL) THEN
            RAISE EXCEPTION 'ent_accueil_visite : le rattachement ne se refait pas' USING ERRCODE = '42501';
        END IF;
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_accueil_visite_rattachement_garde ON public.ent_accueil_visite;
CREATE TRIGGER ent_accueil_visite_rattachement_garde BEFORE UPDATE ON public.ent_accueil_visite
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_visite_rattachement_garde();

CREATE TABLE IF NOT EXISTS ent_accueil_rapprochement (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    visite_id        UUID NOT NULL REFERENCES ent_accueil_visite (id),
    refus_id         UUID NOT NULL REFERENCES ent_accueil_acces_refuse (id),
    statut           TEXT NOT NULL DEFAULT 'a_verifier' CHECK (statut IN ('a_verifier', 'meme_personne', 'homonyme')),
    cree_le          TIMESTAMPTZ NOT NULL,
    decide_par       UUID REFERENCES ent_user (id),
    decide_le        TIMESTAMPTZ,
    UNIQUE (etablissement_id, visite_id),
    CHECK ((statut = 'a_verifier') = (decide_le IS NULL))
);

CREATE TABLE IF NOT EXISTS ent_accueil_livraison (
    id                   UUID PRIMARY KEY,
    etablissement_id     UUID NOT NULL,
    transporteur         TEXT NOT NULL CHECK (char_length(btrim(transporteur)) BETWEEN 1 AND 80),
    description          TEXT NOT NULL CHECK (char_length(btrim(description)) BETWEEN 1 AND 200),
    destinataire_user_id UUID REFERENCES ent_user (id),
    service              TEXT CHECK (service IS NULL OR char_length(btrim(service)) BETWEEN 1 AND 80),
    recue_le             TIMESTAMPTZ NOT NULL,
    recue_par            UUID NOT NULL REFERENCES ent_user (id),
    retiree_le           TIMESTAMPTZ,
    retiree_par          UUID REFERENCES ent_user (id),
    retrait_nom          TEXT CHECK (retrait_nom IS NULL OR char_length(btrim(retrait_nom)) BETWEEN 1 AND 80),
    CHECK (destinataire_user_id IS NOT NULL OR service IS NOT NULL),
    CHECK ((retiree_le IS NULL) = (retiree_par IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_accueil_livraison_idx ON ent_accueil_livraison (etablissement_id, recue_le DESC);

SELECT ent_rls_poser(ARRAY['ent_accueil_rapprochement', 'ent_accueil_livraison']);
