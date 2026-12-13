-- Portes ouvertes : mail de suivi envoyé à la main depuis une session archivée + note 0–10 des familles.
-- Purement additif.
CREATE TABLE IF NOT EXISTS "portes_ouvertes_avis" (
  "id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  "etablissement_id" uuid NOT NULL REFERENCES "etablissement"("id") ON DELETE CASCADE,
  "archive_id" uuid NOT NULL REFERENCES "portes_ouvertes_archive"("id") ON DELETE CASCADE,
  "registration_id" text NOT NULL,
  "email" text NOT NULL,
  "first_name" text NOT NULL DEFAULT '',
  "last_name" text NOT NULL DEFAULT '',
  "child_label" text,
  "cycle" text,
  "visited" boolean NOT NULL DEFAULT false,
  "token_hash" text,
  "sending_at" timestamptz,
  "sent_at" timestamptz,
  "sent_by_name" text,
  "score" integer,
  "comment" text,
  "answered_at" timestamptz,
  "created_at" timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT "portes_ouvertes_avis_score_chk" CHECK ("score" IS NULL OR ("score" >= 0 AND "score" <= 10))
);
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS "portes_ouvertes_avis_archive_email_uidx" ON "portes_ouvertes_avis" ("archive_id", "email");
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS "portes_ouvertes_avis_token_uidx" ON "portes_ouvertes_avis" ("token_hash");
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "portes_ouvertes_avis_etab_idx" ON "portes_ouvertes_avis" ("etablissement_id", "archive_id");
