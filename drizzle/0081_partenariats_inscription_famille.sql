-- Partenariats : inscription réservée aux familles de l'établissement (e-mail vérifié par code),
-- questions et documents paramétrables par offre. Purement additif.
ALTER TABLE "partenariat_offre" ADD COLUMN IF NOT EXISTS "form_questions" jsonb NOT NULL DEFAULT '[]'::jsonb;
--> statement-breakpoint
ALTER TABLE "partenariat_offre" ADD COLUMN IF NOT EXISTS "form_documents" jsonb NOT NULL DEFAULT '[]'::jsonb;
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "eleve_id" uuid REFERENCES "eleve"("id") ON DELETE SET NULL;
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "answers" jsonb NOT NULL DEFAULT '{}'::jsonb;
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "documents" jsonb NOT NULL DEFAULT '[]'::jsonb;
--> statement-breakpoint
ALTER TABLE "partenariat_inscription" ADD COLUMN IF NOT EXISTS "email_verified_at" timestamptz;
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "partenariat_inscription_eleve_idx" ON "partenariat_inscription" ("offre_id", "eleve_id");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "partenariat_acces_famille" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "offre_id" uuid NOT NULL REFERENCES "partenariat_offre"("id") ON DELETE CASCADE,
  "email" text NOT NULL,
  "code_hash" text NOT NULL,
  "attempts" integer NOT NULL DEFAULT 0,
  "code_expires_at" timestamptz NOT NULL,
  "session_hash" text,
  "session_expires_at" timestamptz,
  "verified_at" timestamptz,
  "created_at" timestamptz NOT NULL DEFAULT now()
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "partenariat_acces_famille_email_idx" ON "partenariat_acces_famille" ("offre_id", "email", "created_at");
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS "partenariat_acces_famille_session_uidx" ON "partenariat_acces_famille" ("session_hash");
