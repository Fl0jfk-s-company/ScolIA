-- 7495 — Socle 44, RM12 : durées de conservation réglables par établissement (conception 44 §21.3, à confirmer avec le
-- DPO) et nouveaux objets du journal des consultations (R-RM32). Aucune donnée d'élève. Additive et rejouable. RLS posée.
-- Sans ligne pour un établissement, la purge du matériel est éteinte.

CREATE TABLE IF NOT EXISTS public.ent_materiel_pilotage_conservation (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    prets_mois SMALLINT NOT NULL DEFAULT 12 CHECK (prets_mois BETWEEN 6 AND 120),
    prets_factures_mois SMALLINT NOT NULL DEFAULT 60 CHECK (prets_factures_mois BETWEEN 60 AND 120),
    cles_mois SMALLINT NOT NULL DEFAULT 12 CHECK (cles_mois BETWEEN 6 AND 120),
    casiers_mois SMALLINT NOT NULL DEFAULT 12 CHECK (casiers_mois BETWEEN 6 AND 120),
    reservations_mois SMALLINT NOT NULL DEFAULT 12 CHECK (reservations_mois BETWEEN 6 AND 120),
    conventions_mois SMALLINT NOT NULL DEFAULT 60 CHECK (conventions_mois BETWEEN 60 AND 120),
    interventions_mois SMALLINT NOT NULL DEFAULT 36 CHECK (interventions_mois BETWEEN 36 AND 120),
    securite_mois SMALLINT NOT NULL DEFAULT 120 CHECK (securite_mois BETWEEN 120 AND 360),
    modifie_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE public.ent_materiel_pilotage_consultation
    DROP CONSTRAINT IF EXISTS ent_materiel_pilotage_consultation_objet_check;
ALTER TABLE public.ent_materiel_pilotage_consultation
    ADD CONSTRAINT ent_materiel_pilotage_consultation_objet_check CHECK (objet IN
        ('donnees_personne', 'cles_tableau', 'dgi', 'purge', 'prets', 'restitutions', 'casiers', 'pertes',
         'reservations', 'carnet'));

SELECT ent_rls_poser(ARRAY['ent_materiel_pilotage_conservation']);
