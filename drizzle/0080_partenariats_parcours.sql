-- Partenariats : calendrier commun, créneaux du partenaire (ex. vols BIA), dossier famille par lien personnel.
-- Purement additif : nouvelles tables et nouvelles colonnes avec valeurs par défaut.
CREATE TABLE IF NOT EXISTS "partenariat_etape" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "offre_id" uuid NOT NULL REFERENCES "partenariat_offre"("id") ON DELETE CASCADE,
  "title" text NOT NULL,
  "period_label" text NOT NULL DEFAULT '',
  "description" text NOT NULL DEFAULT '',
  "sort_order" integer NOT NULL DEFAULT 0,
  "created_at" timestamptz NOT NULL DEFAULT now(),
  "updated_at" timestamptz NOT NULL DEFAULT now()
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "partenariat_etape_offre_idx" ON "partenariat_etape" ("etablissement_id", "offre_id", "sort_order");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "partenariat_creneau" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "offre_id" uuid NOT NULL REFERENCES "partenariat_offre"("id") ON DELETE CASCADE,
  "starts_at" timestamptz NOT NULL,
  "ends_at" timestamptz,
  "places" integer NOT NULL DEFAULT 1,
  "location" text NOT NULL DEFAULT '',
  "notes" text NOT NULL DEFAULT '',
  "status" text NOT NULL DEFAULT 'ouvert',
  "cancel_reason" text NOT NULL DEFAULT '',
  "created_by" text NOT NULL DEFAULT 'partenaire',
  "created_at" timestamptz NOT NULL DEFAULT now(),
  "updated_at" timestamptz NOT NULL DEFAULT now()
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "partenariat_creneau_offre_idx" ON "partenariat_creneau" ("etablissement_id", "offre_id", "starts_at");
--> statement-breakpoint
ALTER TABLE "partenariat_offre" ADD COLUMN IF NOT EXISTS "creneaux_enabled" integer NOT NULL DEFAULT 0;
--> statement-breakpoint
ALTER TABLE "partenariat_offre" ADD COLUMN IF NOT EXISTS "creneaux_label" text NOT NULL DEFAULT 'Créneau';
--> statement-breakpoint
ALTER TABLE "partenariat_offre" ADD COLUMN IF NOT EXISTS "creneaux_change_deadline_hours" integer NOT NULL DEFAULT 168;
--> statement-breakpoint
ALTER TABLE "partenariat_offre" ADD COLUMN IF NOT EXISTS "partner_label" text NOT NULL DEFAULT '';
--> statement-breakpoint
ALTER TABLE "partenariat_offre" ADD COLUMN IF NOT EXISTS "partner_token_hash" text;
--> statement-breakpoint
ALTER TABLE "partenariat_offre" ADD COLUMN IF NOT EXISTS "partner_token_created_at" timestamptz;
--> statement-breakpoint
ALTER TABLE "partenariat_offre" ADD COLUMN IF NOT EXISTS "current_etape_id" uuid REFERENCES "partenariat_etape"("id") ON DELETE SET NULL;
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "family_token_hashes" text[] NOT NULL DEFAULT '{}'::text[];
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "payment_status" text NOT NULL DEFAULT 'en_attente';
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "refund_status" text NOT NULL DEFAULT '';
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "refund_label" text NOT NULL DEFAULT '';
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "creneau_id" uuid REFERENCES "partenariat_creneau"("id") ON DELETE SET NULL;
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "creneau_set_by" text;
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "creneau_set_at" timestamptz;
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "partenariat_inscription_creneau_idx" ON "partenariat_inscription" ("creneau_id");
