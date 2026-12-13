-- Choix de spécialités (enseignements transversaux). Purement additif.
CREATE TABLE IF NOT EXISTS "spe_campagne" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "title" text NOT NULL,
  "description" text NOT NULL DEFAULT '',
  "classes" text[] NOT NULL DEFAULT '{}',
  "min_choix" integer NOT NULL DEFAULT 4,
  "max_choix" integer NOT NULL DEFAULT 4,
  "deadline" timestamptz,
  "status" text NOT NULL DEFAULT 'brouillon',
  "created_at" timestamptz NOT NULL DEFAULT now(),
  "updated_at" timestamptz NOT NULL DEFAULT now()
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "spe_campagne_etab_idx" ON "spe_campagne" ("etablissement_id");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "spe_creneau" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "campagne_id" uuid NOT NULL REFERENCES "spe_campagne"("id") ON DELETE CASCADE,
  "spe" text NOT NULL,
  "prof" text NOT NULL DEFAULT '',
  "starts_at" timestamptz NOT NULL,
  "ends_at" timestamptz NOT NULL,
  "places" integer NOT NULL DEFAULT 8,
  "location" text NOT NULL DEFAULT '',
  "created_at" timestamptz NOT NULL DEFAULT now()
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "spe_creneau_campagne_idx" ON "spe_creneau" ("campagne_id", "starts_at");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "spe_eleve_acces" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "campagne_id" uuid NOT NULL REFERENCES "spe_campagne"("id") ON DELETE CASCADE,
  "eleve_id" uuid NOT NULL REFERENCES "eleve"("id") ON DELETE CASCADE,
  "token_hash" text,
  "token_issued_at" timestamptz,
  "validated_at" timestamptz,
  "updated_at" timestamptz NOT NULL DEFAULT now()
);
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS "spe_eleve_acces_uidx" ON "spe_eleve_acces" ("campagne_id", "eleve_id");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "spe_choix" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "campagne_id" uuid NOT NULL REFERENCES "spe_campagne"("id") ON DELETE CASCADE,
  "eleve_id" uuid NOT NULL REFERENCES "eleve"("id") ON DELETE CASCADE,
  "creneau_id" uuid NOT NULL REFERENCES "spe_creneau"("id") ON DELETE CASCADE,
  "spe" text NOT NULL,
  "created_at" timestamptz NOT NULL DEFAULT now()
);
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS "spe_choix_eleve_spe_uidx" ON "spe_choix" ("campagne_id", "eleve_id", "spe");
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS "spe_choix_eleve_creneau_uidx" ON "spe_choix" ("campagne_id", "eleve_id", "creneau_id");
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "spe_choix_creneau_idx" ON "spe_choix" ("creneau_id");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "spe_historique" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "campagne_id" uuid NOT NULL REFERENCES "spe_campagne"("id") ON DELETE CASCADE,
  "eleve_id" uuid REFERENCES "eleve"("id") ON DELETE SET NULL,
  "action" text NOT NULL,
  "detail" text NOT NULL DEFAULT '',
  "acteur" text NOT NULL DEFAULT 'eleve',
  "created_at" timestamptz NOT NULL DEFAULT now()
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "spe_historique_campagne_idx" ON "spe_historique" ("campagne_id", "created_at");
