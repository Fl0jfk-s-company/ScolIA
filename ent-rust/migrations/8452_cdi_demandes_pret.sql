-- 8452 — Socle 45 (CDI), lot BIB9 : l'élève demande un prêt depuis son téléphone, le responsable le valide au comptoir
-- (CDI-161, CDI-162, CCD-17). Désactivé par défaut (S-4507). Close, la demande perd son lien nominatif.
CREATE TABLE IF NOT EXISTS public.ent_cdi_demande_reglage (
    etablissement_id  UUID PRIMARY KEY,
    pret_mobile       BOOLEAN NOT NULL DEFAULT false,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par       UUID
);
CREATE TABLE IF NOT EXISTS public.ent_cdi_demande (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    exemplaire_id     UUID NOT NULL,
    personne_id       UUID REFERENCES public.ent_personne (id),
    demandee_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    etat              TEXT NOT NULL DEFAULT 'en_attente',
    motif_refus       TEXT,
    decidee_le        TIMESTAMPTZ,
    decidee_par       UUID,
    CONSTRAINT ent_cdi_demande_etat_chk CHECK (etat IN ('en_attente', 'validee', 'refusee', 'expiree')),
    CONSTRAINT ent_cdi_demande_personne_chk CHECK (etat <> 'en_attente' OR personne_id IS NOT NULL),
    CONSTRAINT ent_cdi_demande_exemplaire_fkey FOREIGN KEY (etablissement_id, exemplaire_id)
        REFERENCES public.ent_exemplaire (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cdi_demande_attente_uq
    ON public.ent_cdi_demande (etablissement_id, exemplaire_id) WHERE etat = 'en_attente';

SELECT ent_rls_poser(ARRAY['ent_cdi_demande_reglage', 'ent_cdi_demande']);
