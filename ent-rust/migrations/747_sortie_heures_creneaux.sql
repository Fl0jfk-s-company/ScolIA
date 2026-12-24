-- 747 — Heures des créneaux d'une sortie exceptionnelle (matin, midi, soir), réglables par établissement.
-- L'appel s'en sert pour savoir quelles séances couvre une demande acceptée (audit EQ003). Additive, rejouable.
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM information_schema.columns
                    WHERE table_schema = 'public' AND table_name = 'ent_sortie_param' AND column_name = 'midi_debut') THEN
        ALTER TABLE ent_sortie_param
            ADD COLUMN midi_debut TIME NOT NULL DEFAULT '12:00',
            ADD COLUMN apres_midi_debut TIME NOT NULL DEFAULT '14:00',
            ADD COLUMN soir_debut TIME NOT NULL DEFAULT '15:00';
    END IF;
END
$$;
