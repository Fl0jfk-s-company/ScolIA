-- Socle 46, DEM5 : délégations du conseil d'administration à la commission permanente (R-IVD40, IVD-286) et réunion d'agenda
-- ouverte pour une séance (IVD-178).
CREATE TABLE IF NOT EXISTS public.ent_instance_delegation (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    instance_id      UUID NOT NULL,
    objet_type       TEXT NOT NULL CHECK (objet_type IN ('sortie', 'tarif', 'bareme', 'dbm', 'convention', 'contrat', 'structure',
                        'politique_documentaire', 'projet_cvl', 'libre')),
    votee_le         DATE NOT NULL,
    saisi_par        UUID NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_instance_delegation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_instance_delegation_uq UNIQUE (etablissement_id, instance_id, objet_type),
    CONSTRAINT ent_instance_delegation_instance_fk FOREIGN KEY (etablissement_id, instance_id)
        REFERENCES public.ent_instance (etablissement_id, id) ON DELETE CASCADE
);
SELECT ent_rls_poser(ARRAY['ent_instance_delegation']);

ALTER TABLE public.ent_seance ADD COLUMN IF NOT EXISTS reunion_id UUID;
