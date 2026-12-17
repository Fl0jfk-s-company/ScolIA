-- 3070 — Socle 49 (paie), lot RH13c : arrêts déclarés, base du maintien légal au bulletin (`docs/socles/49_PAIE.md` §34 ; R-RH6, R-RH41).
--
-- * `ent_paie_arret` : une période d'arrêt d'un salarié (dates et origine professionnelle ou non, seule distinction utile à la carence).
--   AUCUNE donnée médicale (R-RH6) : ni diagnostic, ni motif, ni pièce. Annulable (erreur de saisie) ; un arrêt annulé ne sert plus
--   au calcul. Deux arrêts d'un même salarié ne se chevauchent pas (vérifié par le serveur).
-- Aucun JSON. Rejouable.

SELECT public.ent_rh_journal_autoriser('arret_declare,arret_annule');

CREATE TABLE IF NOT EXISTS public.ent_paie_arret (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    professionnel BOOLEAN NOT NULL DEFAULT false,
    declare_par UUID NOT NULL REFERENCES public.ent_user (id),
    declare_le TIMESTAMPTZ NOT NULL,
    annule_par UUID REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ,
    CONSTRAINT ent_paie_arret_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_arret_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_arret_dates_chk CHECK (au >= du AND au - du <= 1100),
    CONSTRAINT ent_paie_arret_annule_chk CHECK ((annule_le IS NULL) = (annule_par IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_paie_arret_salarie_idx ON public.ent_paie_arret (etablissement_id, salarie_id, du);

SELECT ent_rls_poser(ARRAY['ent_paie_arret']);
