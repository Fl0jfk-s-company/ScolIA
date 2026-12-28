-- 7801 — Socle 10, lot T8b : pause de midi et amplitude des journées dans le calcul automatique.
--
-- Réglage par établissement (une ligne ; absente = valeurs par défaut du service : pause de midi 60 min pour les élèves et
-- 45 min pour les professeurs, journée de 9 h au plus pour les élèves et 10 h pour les professeurs, souhaitées et non
-- obligatoires). 0 = pas de limite. Les contraintes d'établissement de même nature l'emportent pour leur cible.
-- Additive, rejouable (E8). RLS d'établissement posée ici.

CREATE TABLE IF NOT EXISTS ent_edt_calcul_reglage (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    pause_eleves SMALLINT NOT NULL CHECK (pause_eleves BETWEEN 0 AND 240),
    pause_profs SMALLINT NOT NULL CHECK (pause_profs BETWEEN 0 AND 240),
    amplitude_eleves SMALLINT NOT NULL CHECK (amplitude_eleves = 0 OR amplitude_eleves BETWEEN 60 AND 900),
    amplitude_profs SMALLINT NOT NULL CHECK (amplitude_profs = 0 OR amplitude_profs BETWEEN 60 AND 900),
    obligatoire BOOLEAN NOT NULL DEFAULT false,
    modifie_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE ent_edt_generation ADD COLUMN IF NOT EXISTS pauses_courtes INTEGER NOT NULL DEFAULT 0;
ALTER TABLE ent_edt_generation ADD COLUMN IF NOT EXISTS journees_longues INTEGER NOT NULL DEFAULT 0;
ALTER TABLE ent_edt_generation_manque ADD COLUMN IF NOT EXISTS journee_hors_limite INTEGER NOT NULL DEFAULT 0;

SELECT ent_rls_poser(ARRAY['ent_edt_calcul_reglage']);
