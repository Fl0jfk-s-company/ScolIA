-- 7760 — Socle 51 (post-bac), lot PBA4 : trace des listes d'étudiants de CPGE transmises à l'université (PBA-133).
-- La liste elle-même est produite à la demande ; on garde qui l'a transmise, quand, à quelle université (convention), son
-- empreinte et les étudiants qui y figuraient. Ajout seul. Aucune colonne JSON ni tableau. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cpge_transmission (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    unite_id UUID NOT NULL,
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    convention_id UUID NOT NULL,
    transmise_le DATE NOT NULL,
    nb_etudiants INTEGER NOT NULL CHECK (nb_etudiants >= 1),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cpge_transmission_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cpge_transmission_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cpge_transmission_convention_fk FOREIGN KEY (etablissement_id, convention_id)
        REFERENCES public.ent_cpge_convention_universite (etablissement_id, id) ON DELETE RESTRICT
);
CREATE TABLE IF NOT EXISTS public.ent_cpge_transmission_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    transmission_id UUID NOT NULL,
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cpge_transmission_ligne_uq UNIQUE (etablissement_id, transmission_id, eleve_id),
    CONSTRAINT ent_cpge_transmission_ligne_fk FOREIGN KEY (etablissement_id, transmission_id)
        REFERENCES public.ent_cpge_transmission (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cpge_transmission_ajout_seul ON public.ent_cpge_transmission;
CREATE TRIGGER ent_cpge_transmission_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cpge_transmission
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_ajout_seul();
DROP TRIGGER IF EXISTS ent_cpge_transmission_ligne_ajout_seul ON public.ent_cpge_transmission_ligne;
CREATE TRIGGER ent_cpge_transmission_ligne_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cpge_transmission_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cpge_transmission', 'ent_cpge_transmission_ligne']);
