-- 3074 — Socle 49 (paie), lot RH19c : écritures comptables de la paie, transmises au socle 48 EN BROUILLARD seulement.
--
-- * `ent_paie_compte_schema` : le compte comptable de chaque rôle du schéma de paie (rémunérations 641, cotisations 645, dettes 421,
--   431, 437, prélèvement à la source, provision de congés payés…), par établissement. Sans ligne, la valeur par défaut du schéma
--   usuel s'applique ; DANS TOUS LES CAS le schéma est À CONFIRMER par l'expert-comptable.
-- * `ent_paie_ecriture_transmise` : trace, en ajout seul, de l'écriture en brouillard créée dans la comptabilité pour un journal de
--   paie (un calcul validé) ou pour une provision de congés payés : une seule transmission par objet. La validation de l'écriture reste
--   un geste de la comptabilité (socle 48) ; rien n'est validé ici.
-- Montants en centimes. Aucun JSON. Rejouable.

SELECT public.ent_rh_journal_autoriser('schema_comptable_defini,ecriture_paie_transmise');

CREATE TABLE IF NOT EXISTS public.ent_paie_compte_schema (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    role TEXT NOT NULL CHECK (role ~ '^[a-z][a-z0-9_]{2,59}$'),
    compte_numero TEXT NOT NULL CHECK (compte_numero ~ '^[0-9]{3,10}$'),
    modifie_par UUID NOT NULL REFERENCES public.ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_compte_schema_uq UNIQUE (etablissement_id, role)
);

CREATE TABLE IF NOT EXISTS public.ent_paie_ecriture_transmise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet TEXT NOT NULL CHECK (objet IN ('journal', 'provision_cp')),
    objet_id UUID NOT NULL,
    ecriture_id UUID NOT NULL,
    transmise_par UUID NOT NULL REFERENCES public.ent_user (id),
    transmise_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_ecriture_transmise_uq UNIQUE (etablissement_id, objet, objet_id),
    CONSTRAINT ent_paie_ecriture_transmise_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT
);

DO $$
DECLARE t TEXT := 'ent_paie_ecriture_transmise';
BEGIN
    EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
    EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                   t || '_ajout_seul', t);
    EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
    EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                   t || '_sans_truncate', t);
END $$;

SELECT ent_rls_poser(ARRAY['ent_paie_compte_schema', 'ent_paie_ecriture_transmise']);
