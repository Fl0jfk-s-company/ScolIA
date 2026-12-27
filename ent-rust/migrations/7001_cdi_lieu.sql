-- 7001 — Socle 45 (CDI), lot BIB6 (le lieu) : créneaux d'ouverture, fermetures, responsable présent, venues des élèves
-- (`45_CDI.md` §12, CDI-104, 105, 107, 108, 194, 197 à 199, R-CDI10, R-CDI11, R-CDI28). Additive et rejouable.
-- La présence au CDI est une LOCALISATION, jamais une absence : aucune de ces tables n'alimente l'assiduité.

CREATE TABLE IF NOT EXISTS public.ent_cdi_creneau (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    jour_semaine      SMALLINT NOT NULL,
    debut             TIME NOT NULL,
    fin               TIME NOT NULL,
    jauge             INTEGER NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    retire_le         TIMESTAMPTZ,
    CONSTRAINT ent_cdi_creneau_jour_chk CHECK (jour_semaine BETWEEN 1 AND 7),
    CONSTRAINT ent_cdi_creneau_heures_chk CHECK (fin > debut),
    CONSTRAINT ent_cdi_creneau_jauge_chk CHECK (jauge BETWEEN 1 AND 500)
);
CREATE INDEX IF NOT EXISTS ent_cdi_creneau_jour_idx ON public.ent_cdi_creneau (etablissement_id, jour_semaine) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_cdi_fermeture (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    jour              DATE NOT NULL,
    debut             TIME,
    fin               TIME,
    motif             TEXT NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    CONSTRAINT ent_cdi_fermeture_heures_chk CHECK ((debut IS NULL AND fin IS NULL) OR (debut IS NOT NULL AND fin IS NOT NULL AND fin > debut)),
    CONSTRAINT ent_cdi_fermeture_motif_chk CHECK (char_length(btrim(motif)) BETWEEN 1 AND 200)
);
CREATE INDEX IF NOT EXISTS ent_cdi_fermeture_jour_idx ON public.ent_cdi_fermeture (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_cdi_responsable (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    user_id           UUID NOT NULL,
    jour              DATE NOT NULL,
    debut             TIME NOT NULL,
    fin               TIME NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_responsable_heures_chk CHECK (fin > debut)
);
CREATE INDEX IF NOT EXISTS ent_cdi_responsable_jour_idx ON public.ent_cdi_responsable (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_cdi_venue (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    jour              DATE NOT NULL,
    debut             TIME NOT NULL,
    fin               TIME NOT NULL,
    source            TEXT NOT NULL,
    statut            TEXT NOT NULL,
    envoye_par        UUID,
    arrivee           TIME,
    depart            TIME,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_venue_heures_chk CHECK (fin > debut),
    CONSTRAINT ent_cdi_venue_source_chk CHECK (source IN ('envoi_vs', 'spontane')),
    CONSTRAINT ent_cdi_venue_statut_chk CHECK (statut IN ('attendu', 'present', 'parti', 'annule'))
);
CREATE INDEX IF NOT EXISTS ent_cdi_venue_jour_idx ON public.ent_cdi_venue (etablissement_id, jour);
-- Un élève n'est qu'une fois « attendu » ou « présent » le même jour : pas deux lignes ouvertes.
CREATE UNIQUE INDEX IF NOT EXISTS ent_cdi_venue_ouverte_uniq ON public.ent_cdi_venue (etablissement_id, eleve_id, jour)
    WHERE statut IN ('attendu', 'present');

SELECT ent_rls_poser(ARRAY['ent_cdi_creneau', 'ent_cdi_fermeture', 'ent_cdi_responsable', 'ent_cdi_venue']);
