-- Socle 41 (internat), lot I12 « Pilotage, conformité » : registre des élèves internes (INT-235, C. éduc. R. 442-1),
-- daté et figé. Le registre est généré depuis les séjours d'hébergement (aucune saisie) puis ne change plus : une
-- nouvelle production crée un nouveau registre. Ajout seul, aucune colonne JSON (D-036), aucune donnée de santé (R-IT6).
-- Les indicateurs (INT-230 à INT-232) sont calculés, sans table. Additive et rejouable (E8).

CREATE TABLE IF NOT EXISTS public.ent_internat_registre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    au_date DATE NOT NULL,
    produit_le TIMESTAMPTZ NOT NULL,
    produit_par UUID NOT NULL REFERENCES public.ent_user (id),
    nb_lignes INTEGER NOT NULL CHECK (nb_lignes >= 0),
    CONSTRAINT ent_internat_registre_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_internat_registre_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    registre_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    nom TEXT NOT NULL,
    prenom TEXT NOT NULL,
    date_naissance DATE,
    sexe TEXT,
    adresse TEXT NOT NULL DEFAULT '',
    responsables TEXT NOT NULL DEFAULT '',
    entree DATE NOT NULL,
    sortie DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_internat_registre_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_internat_registre_ligne_registre_cfk FOREIGN KEY (etablissement_id, registre_id)
        REFERENCES public.ent_internat_registre (etablissement_id, id),
    CONSTRAINT ent_internat_registre_ligne_eleve_cfk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_internat_registre_ligne_reg_idx
    ON public.ent_internat_registre_ligne (etablissement_id, registre_id);

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_internat_registre', 'ent_internat_registre_ligne']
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

SELECT public.ent_rls_poser(ARRAY['ent_internat_registre', 'ent_internat_registre_ligne']);
