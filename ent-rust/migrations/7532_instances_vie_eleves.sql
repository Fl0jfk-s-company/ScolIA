-- 7532 — Socle 46, lot DEM8 : vie lycéenne et collégienne (`46_INSTANCES.md` §13, §20.8 ; R-IVD25, R-IVD30). Additive.
--
-- * un projet est déposé par un élève élu au CVL ou au CVC ; il reçoit UNE réponse datée, jamais réécrite ;
-- * l'échéance de réponse (dépôt + 30 jours) est calculée par le code, jamais stockée ;
-- * une formation des délégués a des présences par mandat ;
-- * les absences pour mandat ne sont PAS stockées : elles sont lues (séances, formations, `ent_absence`) et la
--   justification est seulement proposée (R-IVD25).

CREATE TABLE IF NOT EXISTS public.ent_projet_eleves (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL,
    instance_id         UUID NOT NULL,
    porteur_personne_id UUID NOT NULL,
    titre               TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 160 AND titre !~ '[\r\n]'),
    description         TEXT NOT NULL CHECK (char_length(btrim(description)) BETWEEN 1 AND 4000),
    porteurs_texte      TEXT CHECK (porteurs_texte IS NULL OR char_length(porteurs_texte) <= 300),
    depose_par          UUID NOT NULL,
    depose_le           DATE NOT NULL,
    etat                TEXT NOT NULL DEFAULT 'depose'
                        CHECK (etat IN ('depose', 'vote_instance', 'transmis_ca', 'accepte', 'refuse', 'realise', 'abandonne')),
    avis_favorable      BOOLEAN,
    avis                TEXT CHECK (avis IS NULL OR char_length(avis) <= 1000),
    avis_le             DATE,
    ca_seance_id        UUID,
    transmis_le         DATE,
    reponse             TEXT CHECK (reponse IS NULL OR char_length(btrim(reponse)) BETWEEN 1 AND 2000),
    repondu_le          DATE,
    repondu_par         UUID,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_projet_eleves_avis_chk CHECK ((avis_favorable IS NULL) = (avis_le IS NULL)),
    CONSTRAINT ent_projet_eleves_ca_chk CHECK ((ca_seance_id IS NULL) = (transmis_le IS NULL)),
    CONSTRAINT ent_projet_eleves_reponse_chk CHECK ((repondu_le IS NULL) = (reponse IS NULL) AND (repondu_le IS NULL) = (repondu_par IS NULL)),
    CONSTRAINT ent_projet_eleves_etat_reponse_chk CHECK ((etat IN ('accepte', 'refuse', 'realise', 'abandonne')) = (repondu_le IS NOT NULL)),
    CONSTRAINT ent_projet_eleves_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_projet_eleves_instance_fk FOREIGN KEY (etablissement_id, instance_id)
        REFERENCES public.ent_instance (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_projet_eleves_porteur_fk FOREIGN KEY (etablissement_id, porteur_personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_projet_eleves_seance_fk FOREIGN KEY (etablissement_id, ca_seance_id)
        REFERENCES public.ent_seance (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_projet_eleves_instance_idx ON public.ent_projet_eleves (etablissement_id, instance_id);

CREATE TABLE IF NOT EXISTS public.ent_formation_delegues (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    intitule         TEXT NOT NULL CHECK (char_length(btrim(intitule)) BETWEEN 1 AND 160 AND intitule !~ '[\r\n]'),
    date_formation   DATE NOT NULL,
    heure            TIME NOT NULL,
    lieu             TEXT CHECK (lieu IS NULL OR char_length(lieu) <= 160),
    cree_par         UUID NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_formation_delegues_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_formation_delegues_presence (
    etablissement_id UUID NOT NULL,
    formation_id     UUID NOT NULL,
    mandat_id        UUID NOT NULL,
    present          BOOLEAN NOT NULL,
    saisi_par        UUID NOT NULL,
    saisi_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (formation_id, mandat_id),
    CONSTRAINT ent_formation_delegues_presence_formation_fk FOREIGN KEY (etablissement_id, formation_id)
        REFERENCES public.ent_formation_delegues (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_formation_delegues_presence_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_mandat (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_projet_eleves', 'ent_formation_delegues', 'ent_formation_delegues_presence']);
