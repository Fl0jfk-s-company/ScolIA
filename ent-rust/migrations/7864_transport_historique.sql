-- Socle 43, lot PS10 « vie des lignes » — migration 7864. Réf. : docs/socles/43_PERISCOLAIRE_TRANSPORTS.md (PSC-216, 217).
--
-- `ent_transport_exercice` : exercice d'évacuation de car (bonne pratique tracée). `ent_transport_incident` : incident
-- noté sur une ligne (sans nom d'élève). Tous deux en ajout seul. `ent_bul_reglage.activites` : les activités
-- périscolaires de la période s'impriment au bulletin (désactivé par défaut).
-- Additive et rejouable (E8).

CREATE TABLE IF NOT EXISTS public.ent_transport_exercice (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ligne_id UUID NOT NULL,
    jour DATE NOT NULL,
    eleves INTEGER NOT NULL CHECK (eleves BETWEEN 0 AND 500),
    duree_secondes INTEGER CHECK (duree_secondes IS NULL OR duree_secondes BETWEEN 1 AND 3600),
    observations TEXT NOT NULL DEFAULT '' CHECK (char_length(observations) <= 2000),
    cree_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_transport_exercice_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_transport_exercice_ligne_fk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_transport_ligne (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_transport_exercice_ligne_idx
    ON public.ent_transport_exercice (etablissement_id, ligne_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_transport_incident (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ligne_id UUID NOT NULL,
    jour DATE NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('accident', 'comportement', 'vehicule', 'conducteur', 'autre')),
    description TEXT NOT NULL CHECK (char_length(description) BETWEEN 1 AND 1000),
    cree_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_transport_incident_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_transport_incident_ligne_fk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_transport_ligne (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_transport_incident_ligne_idx
    ON public.ent_transport_incident (etablissement_id, ligne_id, jour);

SELECT public.ent_rls_poser(ARRAY['ent_transport_exercice', 'ent_transport_incident']);

ALTER TABLE public.ent_bul_reglage ADD COLUMN IF NOT EXISTS activites BOOLEAN NOT NULL DEFAULT false;
