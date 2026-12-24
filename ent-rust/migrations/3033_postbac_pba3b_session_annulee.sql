-- Socle 51, PBA3-b : une session d'examens BTS annulée peut être préparée à nouveau (contre-revue 631, mineur 9).
-- Le lien épreuve BTS ↔ épreuve d'examen reste en ajout seul, sauf quand la session d'examens est annulée.
CREATE OR REPLACE FUNCTION public.ent_bts_exa_epreuve_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' AND EXISTS (
        SELECT 1 FROM public.ent_exa_epreuve x
          JOIN public.ent_exa_session s ON s.etablissement_id = x.etablissement_id AND s.id = x.session_id
         WHERE x.etablissement_id = OLD.etablissement_id AND x.id = OLD.exa_epreuve_id AND s.etat = 'annulee') THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'ent_bts_exa_epreuve : le lien ne se modifie pas' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_exa_epreuve_garde_trg ON public.ent_bts_exa_epreuve;
CREATE TRIGGER ent_bts_exa_epreuve_garde_trg BEFORE UPDATE OR DELETE ON public.ent_bts_exa_epreuve
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_exa_epreuve_garde();
