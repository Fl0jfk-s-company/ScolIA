-- Socle 19, lot AG2 : plages « occupé » déclarées par une personne (chaque semaine ou un jour), sans motif. Elles
-- comptent dans le libre/occupé et le créneau commun. Additive, rejouable.
CREATE TABLE IF NOT EXISTS ent_agenda_occupe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    jour_semaine SMALLINT CHECK (jour_semaine BETWEEN 1 AND 7),
    jour DATE,
    heure_debut TIME NOT NULL,
    heure_fin TIME NOT NULL CHECK (heure_fin > heure_debut),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((jour_semaine IS NULL) <> (jour IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_agenda_occupe_idx ON ent_agenda_occupe (etablissement_id, user_id);

SELECT ent_rls_poser(ARRAY['ent_agenda_occupe']);
