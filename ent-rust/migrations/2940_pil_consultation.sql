-- 2940 — Socle 47 (pilotage), lot PI0 : journal des lectures du copilote (RD-05, E7). Une ligne par question posée : qui, quand, quelle
-- intention, si elle a été refusée et combien d'élèves ont été **nommés** dans la réponse ; jamais les noms ni le texte de la question
-- (`docs/socles/47_PILOTAGE.md` §3.3). Ajout seul (UPDATE, DELETE et TRUNCATE interdits). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_pil_consultation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    intention TEXT NOT NULL CHECK (char_length(intention) BETWEEN 1 AND 60),
    refusee BOOLEAN NOT NULL,
    nb_eleves_nommes INTEGER NOT NULL CHECK (nb_eleves_nommes >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_pil_consultation_idx ON public.ent_pil_consultation (etablissement_id, cree_le);

CREATE OR REPLACE FUNCTION public.ent_trg_pil_consultation_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_pil_consultation_ajout_seul ON public.ent_pil_consultation;
CREATE TRIGGER ent_pil_consultation_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_pil_consultation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pil_consultation_ajout_seul();
DROP TRIGGER IF EXISTS ent_pil_consultation_sans_truncate ON public.ent_pil_consultation;
CREATE TRIGGER ent_pil_consultation_sans_truncate BEFORE TRUNCATE ON public.ent_pil_consultation
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_pil_consultation_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_pil_consultation']);
