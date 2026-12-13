-- 4401 — Socle 44, lot M3 : réservation de matériel mobile et prêt à un groupe (conception 44 §10, M3).
-- * Un bien `reservable` (chariot de tablettes, vidéoprojecteur mobile) se réserve sur une plage ; deux réservations
--   confirmées du même bien ne se chevauchent jamais, même en concurrence (EXCLUDE USING gist, comme les salles, ND-01).
-- * Un prêt à un groupe (une classe) porte un responsable nommé (agent) ; le détail par élève est facultatif et absent ici
--   (R-M5 étendu : l'emprunteur est un élève, un agent OU une classe, jamais deux). Un seul prêt ouvert par bien reste vrai
--   (l'index de 4400 couvre les trois genres d'emprunteur).
-- * Aucune donnée d'élève, aucun motif. Additive et rejouable. RLS posée.

CREATE EXTENSION IF NOT EXISTS btree_gist;

ALTER TABLE public.ent_materiel_bien ADD COLUMN IF NOT EXISTS reservable BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE public.ent_materiel_pret ADD COLUMN IF NOT EXISTS classe_id UUID;
ALTER TABLE public.ent_materiel_pret ADD COLUMN IF NOT EXISTS responsable_user_id UUID;
ALTER TABLE public.ent_materiel_pret DROP CONSTRAINT IF EXISTS ent_materiel_pret_emprunteur_chk;
ALTER TABLE public.ent_materiel_pret ADD CONSTRAINT ent_materiel_pret_emprunteur_chk CHECK (
    (eleve_id IS NOT NULL)::int + (user_id IS NOT NULL)::int + (classe_id IS NOT NULL)::int = 1);
ALTER TABLE public.ent_materiel_pret DROP CONSTRAINT IF EXISTS ent_materiel_pret_responsable_chk;
ALTER TABLE public.ent_materiel_pret ADD CONSTRAINT ent_materiel_pret_responsable_chk CHECK (
    (classe_id IS NULL AND responsable_user_id IS NULL) OR (classe_id IS NOT NULL AND responsable_user_id IS NOT NULL));
ALTER TABLE public.ent_materiel_pret DROP CONSTRAINT IF EXISTS ent_materiel_pret_classe_fk;
ALTER TABLE public.ent_materiel_pret ADD CONSTRAINT ent_materiel_pret_classe_fk
    FOREIGN KEY (classe_id) REFERENCES public.ent_classe (id) ON DELETE RESTRICT;
CREATE INDEX IF NOT EXISTS ent_materiel_pret_classe_idx
    ON public.ent_materiel_pret (etablissement_id, classe_id) WHERE classe_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_materiel_reservation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    demandeur_user_id UUID NOT NULL,
    intitule TEXT NOT NULL CHECK (char_length(btrim(intitule)) BETWEEN 1 AND 200),
    statut TEXT NOT NULL DEFAULT 'confirmee' CHECK (statut IN ('confirmee', 'annulee')),
    annule_par_user_id UUID,
    annule_le TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_reservation_plage_chk CHECK (fin > debut AND fin <= debut + interval '14 days'),
    CONSTRAINT ent_materiel_reservation_annul_chk CHECK ((statut = 'annulee') = (annule_par_user_id IS NOT NULL)),
    CONSTRAINT ent_materiel_reservation_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_materiel_reservation_pas_de_chevauchement EXCLUDE USING gist (
        etablissement_id WITH =, bien_id WITH =, tstzrange(debut, fin) WITH &&) WHERE (statut = 'confirmee')
);
CREATE INDEX IF NOT EXISTS ent_materiel_reservation_bien_idx
    ON public.ent_materiel_reservation (etablissement_id, bien_id, debut);
CREATE INDEX IF NOT EXISTS ent_materiel_reservation_demandeur_idx
    ON public.ent_materiel_reservation (etablissement_id, demandeur_user_id, debut);

SELECT ent_rls_poser(ARRAY['ent_materiel_reservation']);
