-- 2524 — Socle 26, lot B5b : délibération du conseil d'administration pour le fonds des cantines.
-- Additive et rejouable ; RLS posée. Numéro dans la plage 2520–2539 réservée au socle 26.
--
-- - `brs_fonds_deliberation` : une délibération du conseil d'administration (numéro, date de séance, plafond voté en centimes)
--   rattachée à un fonds. Ajout seul : une délibération ne se modifie ni ne s'efface (une nouvelle la remplace).
-- - Garde : une demande au **fonds des cantines** ne peut être accordée que si la dernière délibération (séance la plus récente, passée ou
--   du jour ; à séance égale, la dernière saisie) vote un plafond au moins égal au plafond annuel courant du fonds. Le fonds social n'est pas concerné.

CREATE TABLE IF NOT EXISTS public.brs_fonds_deliberation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fonds_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (char_length(btrim(numero)) BETWEEN 1 AND 40 AND numero !~ '[\r\n]'),
    seance_le DATE NOT NULL,
    plafond_vote_centimes BIGINT NOT NULL CHECK (plafond_vote_centimes BETWEEN 1 AND 100000000),
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_fonds_deliberation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_fonds_deliberation_numero_uq UNIQUE (etablissement_id, fonds_id, numero),
    CONSTRAINT brs_fonds_deliberation_fonds_fk FOREIGN KEY (etablissement_id, fonds_id)
        REFERENCES public.brs_fonds (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS brs_fonds_deliberation_fonds_idx ON public.brs_fonds_deliberation (etablissement_id, fonds_id, seance_le DESC);
DROP TRIGGER IF EXISTS brs_fonds_deliberation_garde ON public.brs_fonds_deliberation;
CREATE TRIGGER brs_fonds_deliberation_garde BEFORE UPDATE OR DELETE ON public.brs_fonds_deliberation
    FOR EACH ROW EXECUTE FUNCTION public.brs_ajout_seul();

CREATE OR REPLACE FUNCTION public.brs_fonds_demande_deliberation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    f RECORD;
    vote BIGINT;
BEGIN
    IF NEW.statut = 'accordee' AND OLD.statut IS DISTINCT FROM 'accordee' THEN
        SELECT nature, plafond_annuel_centimes INTO f FROM public.brs_fonds
         WHERE etablissement_id = NEW.etablissement_id AND id = NEW.fonds_id;
        IF f.nature = 'cantine' THEN
            SELECT plafond_vote_centimes INTO vote FROM public.brs_fonds_deliberation
             WHERE etablissement_id = NEW.etablissement_id AND fonds_id = NEW.fonds_id
               AND seance_le <= public.ent_aujourdhui_etab(NEW.etablissement_id)
             ORDER BY seance_le DESC, cree_le DESC LIMIT 1;
            IF COALESCE(vote, 0) < f.plafond_annuel_centimes THEN
                RAISE EXCEPTION 'brs_fonds_demande : le fonds des cantines exige que la dernière délibération du conseil d''administration couvre son plafond' USING ERRCODE = '23514';
            END IF;
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_fonds_demande_deliberation_garde ON public.brs_fonds_demande;
CREATE TRIGGER brs_fonds_demande_deliberation_garde BEFORE UPDATE ON public.brs_fonds_demande
    FOR EACH ROW EXECUTE FUNCTION public.brs_fonds_demande_deliberation_garde();

SELECT ent_rls_poser(ARRAY['brs_fonds_deliberation']);
