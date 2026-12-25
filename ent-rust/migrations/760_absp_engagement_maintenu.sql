-- 760 — Socle 15 : engagements d'un agent absent que quelqu'un a jugés « maintenus » (il vient quand même) ou
-- déjà réglés. Les engagements eux-mêmes sont relus à chaque fois chez leur propriétaire (rencontres,
-- rendez-vous, surveillances) : rien n'est copié. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_absp_engagement_maintenu (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    absence_id UUID NOT NULL,
    genre TEXT NOT NULL CHECK (genre IN ('rencontre', 'rendez_vous', 'surveillance')),
    reference_id UUID NOT NULL,
    marque_par_user_id UUID NOT NULL,
    marque_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, absence_id, genre, reference_id),
    CONSTRAINT ent_absp_engagement_maintenu_absence_fk FOREIGN KEY (etablissement_id, absence_id)
        REFERENCES ent_absp_absence (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_absp_engagement_maintenu']);
