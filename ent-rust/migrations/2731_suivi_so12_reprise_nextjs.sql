-- 2731 — Socle 36, lot SO12 « reprise des signalements de l'ancienne application » (36_SUIVI_SOCIAL.md §23 MIG-6, §24 ;
-- SOC-329, SOC-330, CSOC-38, CSOC-49).
--
-- Aucun contenu de l'ancien signalement n'est conservé ici : le fichier est lu sur le poste du psychologue.
-- * `ent_sui_reprise_nextjs` : la décision prise pour chaque signalement (identifiant d'origine haché, transmis en
--   préoccupation ou sans suite à motif codé) ; ajout seul, une décision par signalement.
-- * `ent_sui_reprise_destruction` : le procès-verbal de destruction des fichiers d'origine (nombre et date) ; ajout seul.
-- Additive et rejouable. Règle 38 : fin de tableau.

CREATE TABLE IF NOT EXISTS public.ent_sui_reprise_nextjs (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    origine_empreinte TEXT NOT NULL CHECK (char_length(origine_empreinte) = 64),
    decision TEXT NOT NULL CHECK (decision IN ('preoccupation', 'sans_suite')),
    motif_code TEXT CHECK (motif_code IS NULL OR motif_code IN ('sans_objet', 'deja_traite', 'doublon', 'autre')),
    preoccupation_id UUID,
    decide_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_reprise_nextjs_origine_uq UNIQUE (etablissement_id, origine_empreinte),
    CONSTRAINT ent_sui_reprise_nextjs_preoccupation_fk FOREIGN KEY (etablissement_id, preoccupation_id)
        REFERENCES public.ent_sui_preoccupation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_reprise_nextjs_coherence_chk CHECK (
        (decision = 'preoccupation' AND preoccupation_id IS NOT NULL AND motif_code IS NULL)
        OR (decision = 'sans_suite' AND preoccupation_id IS NULL AND motif_code IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_sui_reprise_destruction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nombre INTEGER NOT NULL CHECK (nombre BETWEEN 0 AND 100000),
    detruit_le DATE NOT NULL,
    decide_par TEXT NOT NULL CHECK (char_length(decide_par) BETWEEN 1 AND 120),
    consigne_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_sui_reprise_destruction_idx ON public.ent_sui_reprise_destruction (etablissement_id, cree_le);

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_sui_reprise_nextjs', 'ent_sui_reprise_destruction'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_sui_ajout_seul()',
                       t || '_ajout_seul', t);
    END LOOP;
END
$$;

SELECT ent_rls_poser(ARRAY['ent_sui_reprise_nextjs', 'ent_sui_reprise_destruction']);
