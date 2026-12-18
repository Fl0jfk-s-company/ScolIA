-- 2465 — Socle 23, lot B12 : demande d'explication sur un bulletin (`23_BULLETINS.md` §24, BUL-260, CB-43).
-- La famille ou l'élève demande une explication sur une appréciation ou une mention d'un bulletin **publié** ; le
-- personnel qui lit les notes de l'élève répond ; chaque demande et sa réponse sont tracées (auteur, dates). Aucun
-- JSON, aucun BYTEA. Additive et rejouable. Les relations sont qualifiées `public.`.

CREATE TABLE IF NOT EXISTS public.ent_bul_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bulletin_id UUID NOT NULL REFERENCES public.ent_bulletin (id) ON DELETE RESTRICT,
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id) ON DELETE RESTRICT,
    demandeur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    nature TEXT NOT NULL DEFAULT 'explication',
    cible TEXT NOT NULL,
    matiere TEXT,
    message TEXT NOT NULL,
    etat TEXT NOT NULL DEFAULT 'ouverte',
    reponse TEXT,
    repondu_par UUID REFERENCES public.ent_user (id),
    repondu_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bul_demande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bul_demande_nature_chk CHECK (nature IN ('explication')),
    CONSTRAINT ent_bul_demande_cible_chk CHECK (cible IN ('appreciation', 'mention', 'moyenne', 'autre')),
    CONSTRAINT ent_bul_demande_etat_chk CHECK (etat IN ('ouverte', 'repondue')),
    CONSTRAINT ent_bul_demande_matiere_chk CHECK (matiere IS NULL OR char_length(btrim(matiere)) BETWEEN 1 AND 120),
    CONSTRAINT ent_bul_demande_message_chk CHECK (char_length(btrim(message)) BETWEEN 1 AND 1000),
    CONSTRAINT ent_bul_demande_reponse_chk CHECK (reponse IS NULL OR char_length(btrim(reponse)) BETWEEN 1 AND 1500),
    CONSTRAINT ent_bul_demande_coherence_chk CHECK (
        (etat = 'ouverte' AND reponse IS NULL AND repondu_par IS NULL AND repondu_le IS NULL)
        OR (etat = 'repondue' AND reponse IS NOT NULL AND repondu_par IS NOT NULL AND repondu_le IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_bul_demande_bulletin_idx ON public.ent_bul_demande (etablissement_id, bulletin_id);
CREATE INDEX IF NOT EXISTS ent_bul_demande_ouvertes_idx ON public.ent_bul_demande (etablissement_id, cree_le) WHERE etat = 'ouverte';

-- Une demande ne se supprime jamais ; seule la réponse s'ajoute, une fois (ouverte → repondue).
CREATE OR REPLACE FUNCTION public.ent_bul_demande_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_bul_demande : une demande ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'repondue' THEN
        RAISE EXCEPTION 'ent_bul_demande : demande déjà répondue' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.bulletin_id IS DISTINCT FROM OLD.bulletin_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.demandeur_user_id IS DISTINCT FROM OLD.demandeur_user_id OR NEW.nature IS DISTINCT FROM OLD.nature
       OR NEW.cible IS DISTINCT FROM OLD.cible OR NEW.matiere IS DISTINCT FROM OLD.matiere
       OR NEW.message IS DISTINCT FROM OLD.message OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_bul_demande : seule la réponse s''ajoute' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS ent_bul_demande_garde ON public.ent_bul_demande;
CREATE TRIGGER ent_bul_demande_garde BEFORE UPDATE OR DELETE ON public.ent_bul_demande
    FOR EACH ROW EXECUTE FUNCTION public.ent_bul_demande_garde();

SELECT ent_rls_poser(ARRAY['ent_bul_demande']);
