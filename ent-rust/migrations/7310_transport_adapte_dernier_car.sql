-- 7310 — Socle 43, PS5 : transport adapté (logistique seulement, aucun diagnostic) et alerte « dernier car ».
-- Additive et rejouable. RLS par `ent_rls_poser` ; les faits ne se suppriment pas (`ent_per_garde`).

CREATE TABLE IF NOT EXISTS public.ent_transport_adapte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    organisateur TEXT NOT NULL CHECK (organisateur IN ('region', 'departement', 'commune', 'etablissement', 'autre')),
    vehicule TEXT NOT NULL CHECK (vehicule IN ('taxi', 'vehicule_adapte', 'famille_indemnisee', 'autre')),
    transporteur TEXT NOT NULL DEFAULT '' CHECK (length(transporteur) <= 100),
    telephone TEXT NOT NULL DEFAULT '' CHECK (length(telephone) <= 20),
    reference_decision TEXT NOT NULL DEFAULT '' CHECK (length(reference_decision) <= 60),
    jours SMALLINT[] NOT NULL CHECK (cardinality(jours) BETWEEN 1 AND 7 AND jours <@ ARRAY[1, 2, 3, 4, 5, 6, 7]::SMALLINT[]),
    heure_arrivee TIME,
    heure_depart TIME,
    fauteuil BOOLEAN NOT NULL DEFAULT false,
    accompagnateur BOOLEAN NOT NULL DEFAULT false,
    du DATE NOT NULL,
    au DATE,
    clos_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_transport_adapte_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_transport_adapte_dates_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_transport_adapte_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_transport_adapte_eleve_idx ON public.ent_transport_adapte (etablissement_id, eleve_id);
DROP TRIGGER IF EXISTS ent_transport_adapte_garde_trg ON public.ent_transport_adapte;
CREATE TRIGGER ent_transport_adapte_garde_trg BEFORE DELETE ON public.ent_transport_adapte
    FOR EACH ROW EXECUTE FUNCTION public.ent_per_garde();

-- Une famille n'est prévenue qu'une fois par élève et par jour.
CREATE TABLE IF NOT EXISTS public.ent_transport_alerte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    jour DATE NOT NULL,
    fin TIME NOT NULL,
    depart TIME NOT NULL,
    familles_prevenues INTEGER NOT NULL DEFAULT 0 CHECK (familles_prevenues >= 0),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_transport_alerte_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_transport_alerte_jour_uq UNIQUE (etablissement_id, eleve_id, jour),
    CONSTRAINT ent_transport_alerte_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);

SELECT public.ent_rls_poser(ARRAY['ent_transport_adapte', 'ent_transport_alerte']);
