-- 7927 — Socle 48, lot CG20 : adresse de réception propre à chaque établissement, et purge des messages rejetés.
-- Additive et rejouable.

ALTER TABLE public.ent_cg_reception_reglage
    ADD COLUMN IF NOT EXISTS jours_conservation_rejetes SMALLINT NOT NULL DEFAULT 30
        CHECK (jours_conservation_rejetes BETWEEN 0 AND 180);

-- Fichier d'un message rejeté détruit (le journal de réception reste).
ALTER TABLE public.ent_cg_courriel_recu ADD COLUMN IF NOT EXISTS purge_le TIMESTAMPTZ;
ALTER TABLE public.ent_cg_courriel_recu DROP CONSTRAINT IF EXISTS ent_cg_courriel_recu_purge_rejetes;
ALTER TABLE public.ent_cg_courriel_recu
    ADD CONSTRAINT ent_cg_courriel_recu_purge_rejetes CHECK (purge_le IS NULL OR etat = 'rejete');

-- Une adresse ne désigne qu'un établissement, sans tenir compte de la casse ni des espaces. Des doublons saisis avant la
-- règle : le plus ancien réglage garde l'adresse, les autres reviennent à leur adresse attribuée. Le propriétaire de la
-- table doit voir toutes les lignes le temps de la reprise.
ALTER TABLE public.ent_cg_reception_reglage NO FORCE ROW LEVEL SECURITY;
UPDATE public.ent_cg_reception_reglage r SET adresse = NULL
 WHERE r.adresse IS NOT NULL
   AND EXISTS (SELECT 1 FROM public.ent_cg_reception_reglage a
                WHERE lower(regexp_replace(a.adresse, '\s', '', 'g')) = lower(regexp_replace(r.adresse, '\s', '', 'g'))
                  AND (a.maj_le, a.etablissement_id) < (r.maj_le, r.etablissement_id));
ALTER TABLE public.ent_cg_reception_reglage FORCE ROW LEVEL SECURITY;

CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_reception_reglage_adresse_uq
    ON public.ent_cg_reception_reglage (lower(regexp_replace(adresse, '\s', '', 'g'))) WHERE adresse IS NOT NULL;
