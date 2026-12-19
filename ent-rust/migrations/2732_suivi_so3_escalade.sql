-- 2732 — Socle 36, lot SO3 : escalade d'une préoccupation non prise en charge (R-SOC35 : jamais de silence).
-- `ent_sui_preoccupation_escalade` : une ligne par palier (délégué, puis chef), posée par le worker ; ajout seul.
-- Une préoccupation escaladée devient visible de toute la cellule protection, même adressée à un professionnel.
-- Additive et rejouable. Règle 38 : fin de tableau.

CREATE TABLE IF NOT EXISTS public.ent_sui_preoccupation_escalade (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    preoccupation_id UUID NOT NULL,
    palier TEXT NOT NULL CHECK (palier IN ('delegue', 'chef')),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (preoccupation_id, palier),
    CONSTRAINT ent_sui_preoccupation_escalade_fk FOREIGN KEY (etablissement_id, preoccupation_id)
        REFERENCES public.ent_sui_preoccupation (etablissement_id, id) ON DELETE RESTRICT
);

DROP TRIGGER IF EXISTS ent_sui_preoccupation_escalade_ajout_seul ON public.ent_sui_preoccupation_escalade;
CREATE TRIGGER ent_sui_preoccupation_escalade_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_sui_preoccupation_escalade
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul();
DROP TRIGGER IF EXISTS ent_sui_preoccupation_escalade_truncate ON public.ent_sui_preoccupation_escalade;
CREATE TRIGGER ent_sui_preoccupation_escalade_truncate BEFORE TRUNCATE ON public.ent_sui_preoccupation_escalade
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sui_preoccupation_escalade']);
