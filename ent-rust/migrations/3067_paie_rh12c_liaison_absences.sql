-- 3067 — Socle 49 (paie), lot RH12c : liaison des natures d'absence du socle 15 avec le traitement de paie (retenue d'absence non
-- rémunérée, arrêt, congé), par établissement. Sans liaison, une absence arrêtée n'entre PAS dans le calcul : le calcul est refusé
-- et liste les natures à lier (jamais de devinette sur un traitement de paie, [NV] expert paie, Q-RH5).
-- Une ligne = une nature codée du socle 15 et son traitement. Se modifie (dernière valeur en vigueur) ; chaque changement est
-- au journal RH (qui, quand, ancienne et nouvelle valeur). Aucune donnée personnelle, aucun motif médical. Aucun JSON. Rejouable.

SELECT public.ent_rh_journal_autoriser('liaison_absence_definie');

CREATE TABLE IF NOT EXISTS public.ent_paie_absence_liaison (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature_code TEXT NOT NULL CHECK (nature_code ~ '^[a-z][a-z0-9_]{1,59}$'),
    -- Traitement dans le moteur : retenue (absence non rémunérée), arrêt (retenue, maintien et IJSS en RH13a) ou congé.
    traitement TEXT NOT NULL CHECK (traitement IN ('non_remuneree', 'arret', 'conge')),
    modifie_par UUID NOT NULL REFERENCES public.ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_paie_absence_liaison_uq UNIQUE (etablissement_id, nature_code)
);

SELECT ent_rls_poser(ARRAY['ent_paie_absence_liaison']);
