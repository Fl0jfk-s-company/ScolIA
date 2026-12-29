-- Socle 36, SO6 (SOC-318, CSOC-15) : un membre de la commission qui reconnaît une famille se retire du dossier. Ajout seul.

CREATE TABLE IF NOT EXISTS public.ent_fs_retrait (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    membre_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fs_retrait_uq UNIQUE (etablissement_id, demande_id, membre_user_id),
    CONSTRAINT ent_fs_retrait_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_fs_demande (etablissement_id, id) ON DELETE RESTRICT
);

DROP TRIGGER IF EXISTS ent_fs_retrait_ajout_seul ON public.ent_fs_retrait;
CREATE TRIGGER ent_fs_retrait_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_fs_retrait
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul();
DROP TRIGGER IF EXISTS ent_fs_retrait_truncate ON public.ent_fs_retrait;
CREATE TRIGGER ent_fs_retrait_truncate BEFORE TRUNCATE ON public.ent_fs_retrait
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_fs_retrait']);
