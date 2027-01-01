-- 8695 — Socle 40 (R4 : RES-104, RES-111, RES-144, R-RS28) : choix du plat de la veille et indisponibilités de la
-- réservation qui prolongent les heures limites. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_repas_choix_plat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    activite_id UUID NOT NULL,
    jour DATE NOT NULL,
    plat_id UUID NOT NULL,
    choisi_par UUID NOT NULL,
    choisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_choix_plat_uq UNIQUE (etablissement_id, eleve_id, activite_id, jour),
    CONSTRAINT ent_repas_choix_plat_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_repas_choix_plat_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_repas_activite (etablissement_id, id),
    CONSTRAINT ent_repas_choix_plat_plat_fk FOREIGN KEY (etablissement_id, plat_id)
        REFERENCES public.ent_repas_plat (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_repas_choix_plat_jour_idx ON public.ent_repas_choix_plat (etablissement_id, activite_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_repas_incident (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    debut TIMESTAMP NOT NULL,
    fin TIMESTAMP NOT NULL,
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 200),
    declare_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_incident_ordre_chk CHECK (fin > debut AND fin - debut <= INTERVAL '7 days')
);
CREATE INDEX IF NOT EXISTS ent_repas_incident_idx ON public.ent_repas_incident (etablissement_id, fin);

SELECT ent_rls_poser(ARRAY['ent_repas_choix_plat', 'ent_repas_incident']);
