-- Socle 19, lot AG9 : l'accueil note l'arrivée d'une personne attendue à un rendez-vous ; l'hôte est prévenu.
ALTER TABLE ent_agenda_rdv ADD COLUMN IF NOT EXISTS arrivee_le TIMESTAMPTZ;
