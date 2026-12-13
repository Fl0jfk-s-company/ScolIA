-- 2763 — Socle 38 examens, lot EX4 « surveillances » (`38_EXAMENS.md` §20.3 ; EXA-150 à 158, R-EX15, CEX-11 à CEX-13).
--
-- 1. `ent_exa_surveillance` : une personne dans une salle d'épreuve, avec un rôle. Une personne ne surveille pas deux salles
--    dont les créneaux se recouvrent (CEX-11) ; une salle ne se surveille que si l'épreuve est prévue.
-- 2. `ent_exa_indisponibilite` : créneau où une personne ne peut pas surveiller, **sans motif** (minimisation).
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_exa_surveillance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salle_epreuve_id UUID NOT NULL,
    user_id UUID NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('surveillant', 'secretaire', 'lecteur', 'appariteur')),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_surveillance_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_surveillance_pers_uq UNIQUE (etablissement_id, salle_epreuve_id, user_id),
    CONSTRAINT ent_exa_surveillance_salle_fk FOREIGN KEY (etablissement_id, salle_epreuve_id)
        REFERENCES public.ent_exa_salle (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_surveillance_user_idx ON public.ent_exa_surveillance (etablissement_id, user_id);

CREATE TABLE IF NOT EXISTS public.ent_exa_indisponibilite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    du TIMESTAMPTZ NOT NULL,
    au TIMESTAMPTZ NOT NULL,
    declare_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_indisponibilite_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_indisponibilite_ordre_chk CHECK (au > du)
);
CREATE INDEX IF NOT EXISTS ent_exa_indisponibilite_user_idx ON public.ent_exa_indisponibilite (etablissement_id, user_id, du);

CREATE OR REPLACE FUNCTION public.ent_exa_surveillance_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_debut TIMESTAMPTZ;
    v_fin TIMESTAMPTZ;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'UPDATE' THEN
        RAISE EXCEPTION 'ent_exa_surveillance : une surveillance se retire et se recrée, elle ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    SELECT e.etat, e.debut, s.fin_prevue INTO v_etat, v_debut, v_fin
      FROM public.ent_exa_salle s JOIN public.ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id
     WHERE s.etablissement_id = NEW.etablissement_id AND s.id = NEW.salle_epreuve_id;
    IF v_etat IS DISTINCT FROM 'prevue' THEN
        RAISE EXCEPTION 'ent_exa_surveillance : l''épreuve n''est plus prévue' USING ERRCODE = '23514';
    END IF;
    IF EXISTS (SELECT 1 FROM public.ent_exa_surveillance x
                 JOIN public.ent_exa_salle s2 ON s2.etablissement_id = x.etablissement_id AND s2.id = x.salle_epreuve_id
                 JOIN public.ent_exa_epreuve e2 ON e2.etablissement_id = s2.etablissement_id AND e2.id = s2.epreuve_id AND e2.etat = 'prevue'
                WHERE x.etablissement_id = NEW.etablissement_id AND x.user_id = NEW.user_id AND x.id <> NEW.id
                  AND e2.debut < v_fin AND s2.fin_prevue > v_debut) THEN
        RAISE EXCEPTION 'ent_exa_surveillance : cette personne surveille déjà une autre salle sur ce créneau' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_surveillance_garde_trg ON public.ent_exa_surveillance;
CREATE TRIGGER ent_exa_surveillance_garde_trg BEFORE INSERT OR UPDATE ON public.ent_exa_surveillance
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_surveillance_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_surveillance', 'ent_exa_indisponibilite']);
