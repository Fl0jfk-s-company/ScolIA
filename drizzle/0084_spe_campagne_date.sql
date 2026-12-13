-- Choix de spécialités : jour de l'événement. Purement additif.
ALTER TABLE "spe_campagne" ADD COLUMN IF NOT EXISTS "event_date" date;
