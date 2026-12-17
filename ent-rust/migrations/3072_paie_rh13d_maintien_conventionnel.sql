-- 3072 — Socle 49 (paie), lot RH13d : maintien de salaire conventionnel (convention collective EPNL, IDCC 3218).
--
-- * La règle d'une nature d'absence peut désormais choisir le maintien « conventionnel » en plus de « aucun » et « légal ».
-- * Le texte de la convention (chapitre sur la maladie) n'est pas librement consultable : AUCUNE valeur n'est déposée. Les valeurs
--   (`ccn_maintien_*`) sont à saisir au référentiel d'après le texte et à faire valider par une autre personne (R-RH53) ; tant
--   qu'elles manquent, le calcul d'un mois d'arrêt concerné se bloque. Même formule que le maintien légal (taux en deux périodes,
--   carence, ancienneté minimale, durée de base et majoration d'ancienneté).
-- Aucun JSON. Rejouable.

DO $$
DECLARE c RECORD;
BEGIN
    FOR c IN SELECT conname FROM pg_constraint
              WHERE conrelid = 'public.ent_paie_maintien_regle'::regclass AND contype = 'c'
                AND pg_get_constraintdef(oid) LIKE '%aucun%' LOOP
        EXECUTE format('ALTER TABLE public.ent_paie_maintien_regle DROP CONSTRAINT %I', c.conname);
    END LOOP;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'public.ent_paie_maintien_regle'::regclass
                    AND conname = 'ent_paie_maintien_regle_maintien_chk') THEN
        ALTER TABLE public.ent_paie_maintien_regle ADD CONSTRAINT ent_paie_maintien_regle_maintien_chk
            CHECK (maintien IN ('aucun', 'legal', 'conventionnel'));
    END IF;
END $$;
