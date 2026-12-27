-- 3096 — Socle 49 (paie), lot RH16 : bulletin complet FIGÉ à la validation (mentions de l'art. R3243-1), mentions de
-- l'employeur qui manquaient (adresse, code APE), opposition au bulletin électronique et archives. Additive et rejouable.

SELECT public.ent_rh_journal_autoriser('bulletin_opposition_posee,bulletin_opposition_levee,bulletins_archive_lue,employeur_mentions_definies,certificat_travail_edite,recu_solde_edite,aesh_noms_lus');

ALTER TABLE public.ent_rh_employeur ADD COLUMN IF NOT EXISTS adresse TEXT CHECK (adresse IS NULL OR char_length(btrim(adresse)) BETWEEN 5 AND 300);
ALTER TABLE public.ent_rh_employeur ADD COLUMN IF NOT EXISTS code_ape TEXT CHECK (code_ape IS NULL OR code_ape ~ '^[0-9]{2}\.[0-9]{2}[A-Z]$');

-- Le PDF conservé : écrit une fois, jamais modifié ni supprimé. `contenu` : les clés et valeurs du rendu (dépôt au coffre).
CREATE TABLE IF NOT EXISTS public.ent_paie_bulletin_fige (
    bulletin_id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    pdf BYTEA NOT NULL,
    contenu TEXT NOT NULL,
    empreinte_sha256 TEXT NOT NULL CHECK (empreinte_sha256 ~ '^[0-9a-f]{64}$'),
    fige_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_bulletin_fige_bulletin_fk FOREIGN KEY (etablissement_id, bulletin_id)
        REFERENCES public.ent_paie_bulletin (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_paie_bulletin_fige_ajout_seul ON public.ent_paie_bulletin_fige;
CREATE TRIGGER ent_paie_bulletin_fige_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_paie_bulletin_fige
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_paie_bulletin_fige_sans_truncate ON public.ent_paie_bulletin_fige;
CREATE TRIGGER ent_paie_bulletin_fige_sans_truncate BEFORE TRUNCATE ON public.ent_paie_bulletin_fige
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_paie_bulletin_fige']);
