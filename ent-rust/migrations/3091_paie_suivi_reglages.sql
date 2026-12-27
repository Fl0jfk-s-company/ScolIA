-- 3091 — Socle 49 (paie), lot RH8 (suite) : réglages du suivi des salariés par établissement (S-4912 et suivants).
-- La pratique varie (accord d'entreprise plus court que les 4 ans, seuil et délai de l'entretien de retour, demande de formation
-- par le salarié lui-même). Sans ligne, les valeurs par défaut s'appliquent. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_rh_suivi_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    parcours_mois INT NOT NULL DEFAULT 48 CHECK (parcours_mois BETWEEN 12 AND 48),
    retour_absence_jours INT NOT NULL DEFAULT 180 CHECK (retour_absence_jours BETWEEN 30 AND 730),
    delai_retour_jours INT NOT NULL DEFAULT 30 CHECK (delai_retour_jours BETWEEN 1 AND 180),
    demande_par_salarie BOOLEAN NOT NULL DEFAULT true,
    modifie_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT ent_rls_poser(ARRAY['ent_rh_suivi_reglage']);
