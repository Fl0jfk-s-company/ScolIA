-- 7257 — Socle 41 (internat), INT-219 : vérification d'honorabilité des personnels de nuit (S-4111).
-- SEULS le statut de la vérification, sa date et son échéance sont enregistrés : jamais le contenu d'un casier, ni pièce,
-- ni commentaire (aucune colonne de texte libre). Ajout seul : la dernière saisie fait foi. Lectures journalisées.
-- Additive et rejouable (E8).

CREATE TABLE IF NOT EXISTS public.ent_internat_honorabilite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL REFERENCES public.ent_user (id),
    statut TEXT NOT NULL CHECK (statut IN ('valide', 'non_valide')),
    verifie_le DATE NOT NULL,
    echeance DATE NOT NULL,
    saisi_par UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT ent_internat_honorabilite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_internat_honorabilite_periode_chk CHECK (echeance > verifie_le)
);
CREATE INDEX IF NOT EXISTS ent_internat_honorabilite_idx
    ON public.ent_internat_honorabilite (etablissement_id, user_id, saisi_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_internat_honorabilite_lecture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lu_par UUID NOT NULL REFERENCES public.ent_user (id),
    lu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_internat_honorabilite_lecture_etab_id_uq UNIQUE (etablissement_id, id)
);

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_internat_honorabilite', 'ent_internat_honorabilite_lecture']
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW '
                       'EXECUTE FUNCTION public.ent_internat_i2_ajout_seul()', t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT '
                       'EXECUTE FUNCTION public.ent_internat_sans_truncate()', t || '_sans_truncate', t);
    END LOOP;
END
$$;

SELECT public.ent_rls_poser(ARRAY['ent_internat_honorabilite', 'ent_internat_honorabilite_lecture']);
