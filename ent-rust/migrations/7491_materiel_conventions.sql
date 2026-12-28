-- 7491 — Socle 44, lot RM9 : conventions de mise à disposition de locaux à des tiers (conception 44 §16.1, R-RM30).
-- Les créneaux d'une convention signée deviennent des réservations de salles ordinaires (agenda), rattachées ici.
-- Aucune suppression d'une convention : elle se résilie. Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_materiel_conventions_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Public : avis du conseil d'administration et collectivité exigés (C. éduc. L213-2-2, L214-6-2).
    secteur TEXT NOT NULL DEFAULT 'public' CHECK (secteur IN ('public', 'prive')),
    assurance_obligatoire BOOLEAN NOT NULL DEFAULT true,
    fin_rappel_jours INTEGER NOT NULL DEFAULT 30 CHECK (fin_rappel_jours BETWEEN 7 AND 180),
    preventif_anticipation_jours INTEGER NOT NULL DEFAULT 14 CHECK (preventif_anticipation_jours BETWEEN 0 AND 90),
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_conventions (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    tiers_nom TEXT NOT NULL CHECK (char_length(btrim(tiers_nom)) BETWEEN 1 AND 120),
    tiers_contact TEXT CHECK (tiers_contact IS NULL OR char_length(tiers_contact) <= 200),
    objet TEXT NOT NULL CHECK (char_length(btrim(objet)) BETWEEN 1 AND 300),
    du DATE NOT NULL,
    au DATE NOT NULL,
    collectivite TEXT CHECK (collectivite IS NULL OR char_length(collectivite) <= 120),
    avis_ca_reference TEXT CHECK (avis_ca_reference IS NULL OR char_length(avis_ca_reference) <= 120),
    assurance_reference TEXT CHECK (assurance_reference IS NULL OR char_length(assurance_reference) <= 120),
    assurance_fin DATE,
    conditions TEXT CHECK (conditions IS NULL OR char_length(conditions) <= 2000),
    document_ref TEXT CHECK (document_ref IS NULL OR char_length(document_ref) <= 200),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'signee', 'resiliee')),
    signee_le DATE,
    motif_resiliation TEXT CHECK (motif_resiliation IS NULL OR char_length(motif_resiliation) <= 300),
    version INTEGER NOT NULL DEFAULT 1,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_conventions_periode_chk CHECK (au >= du AND au <= du + 366),
    CONSTRAINT ent_materiel_conventions_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_conventions_creneau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    convention_id UUID NOT NULL,
    salle_id UUID NOT NULL,
    jour_semaine SMALLINT NOT NULL CHECK (jour_semaine BETWEEN 1 AND 7),
    heure_debut TIME NOT NULL,
    heure_fin TIME NOT NULL,
    CONSTRAINT ent_materiel_conventions_creneau_heures_chk CHECK (heure_fin > heure_debut),
    CONSTRAINT ent_materiel_conventions_creneau_conv_fk FOREIGN KEY (etablissement_id, convention_id)
        REFERENCES public.ent_materiel_conventions (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_materiel_conventions_creneau_salle_fk FOREIGN KEY (etablissement_id, salle_id)
        REFERENCES public.ent_salle (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_conventions_creneau_idx
    ON public.ent_materiel_conventions_creneau (etablissement_id, convention_id);

CREATE TABLE IF NOT EXISTS public.ent_materiel_conventions_reservation (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reservation_id UUID NOT NULL,
    convention_id UUID NOT NULL,
    salle_id UUID NOT NULL,
    jour DATE NOT NULL,
    heure_debut TIME NOT NULL,
    PRIMARY KEY (etablissement_id, reservation_id),
    CONSTRAINT ent_materiel_conventions_reservation_res_fk FOREIGN KEY (etablissement_id, reservation_id)
        REFERENCES public.ent_agenda_reservation (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_materiel_conventions_reservation_conv_fk FOREIGN KEY (etablissement_id, convention_id)
        REFERENCES public.ent_materiel_conventions (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_conventions_reservation_idx
    ON public.ent_materiel_conventions_reservation (etablissement_id, convention_id, jour);

SELECT ent_rls_poser(ARRAY['ent_materiel_conventions_reglage', 'ent_materiel_conventions',
    'ent_materiel_conventions_creneau', 'ent_materiel_conventions_reservation']);
