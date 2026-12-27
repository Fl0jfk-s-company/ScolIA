-- 3094 — Socle 49 (paie), lot RH3c : acquisition mensuelle automatique. Mémoire des mois déjà évalués par (salarié, compteur) :
-- un mois rogné à zéro par le plafond ne doit pas être recrédité plus tard quand le solde redescend. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_rh_acquisition_faite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    type_id UUID NOT NULL,
    mois DATE NOT NULL,
    traite_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_acquisition_faite_uq UNIQUE (etablissement_id, salarie_id, type_id, mois),
    CONSTRAINT ent_rh_acquisition_faite_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_acquisition_faite_type_fk FOREIGN KEY (etablissement_id, type_id)
        REFERENCES public.ent_rh_compteur_type (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_rh_acquisition_faite']);
