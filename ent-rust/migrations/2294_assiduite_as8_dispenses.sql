-- 2294 — Socle 12, lot AS8 : dispenses de présence (≠ inaptitude, RA-27) et demandes de dispense (DA-16).
-- Réf. : 12_ASSIDUITE.md §12, §17.7, §22.5. Additive et rejouable ; RLS posée ; aucune colonne JSON ; AUCUNE donnée médicale
-- (l'inaptitude et son certificat restent au socle 34). La famille et l'élève **demandent**, la vie scolaire **décide**.
-- Portée : une matière, un cours (créneau récurrent) ou une séance ; avec ou sans présence requise
-- (sans présence requise : l'élève est « attendu ailleurs (dispensé) », jamais compté absent ; avec : « présent, dispensé de pratique »).

CREATE TABLE IF NOT EXISTS ent_asd_dispense (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    portee TEXT NOT NULL CHECK (portee IN ('matiere', 'cours', 'seance')),
    matiere_id UUID,
    cours_id UUID,
    seance_id UUID,
    debut DATE NOT NULL,
    fin DATE NOT NULL,
    presence_requise BOOLEAN NOT NULL,
    -- Libellé neutre (« Piscine du jeudi ») : jamais d'information de santé, rappelé à l'écran.
    intitule TEXT CHECK (intitule IS NULL OR length(btrim(intitule)) BETWEEN 1 AND 80),
    origine TEXT NOT NULL CHECK (origine IN ('decision', 'demande')),
    demande_id UUID,
    etat TEXT NOT NULL DEFAULT 'active' CHECK (etat IN ('active', 'close', 'annulee')),
    decide_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_asd_dispense_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_asd_dispense_jours_chk CHECK (fin >= debut AND fin - debut <= 366),
    CONSTRAINT ent_asd_dispense_portee_chk CHECK (
        (portee = 'matiere' AND matiere_id IS NOT NULL AND cours_id IS NULL AND seance_id IS NULL)
        OR (portee = 'cours' AND cours_id IS NOT NULL AND matiere_id IS NULL AND seance_id IS NULL)
        OR (portee = 'seance' AND seance_id IS NOT NULL AND matiere_id IS NULL AND cours_id IS NULL AND debut = fin)),
    CONSTRAINT ent_asd_dispense_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_asd_dispense_eleve_idx ON ent_asd_dispense (etablissement_id, eleve_id, debut);
CREATE INDEX IF NOT EXISTS ent_asd_dispense_actives_idx ON ent_asd_dispense (etablissement_id, fin) WHERE etat = 'active';

-- Historique : une ligne par pose, raccourcissement, clôture ou annulation (ajout seul côté code).
CREATE TABLE IF NOT EXISTS ent_asd_dispense_version (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dispense_id UUID NOT NULL,
    evenement TEXT NOT NULL CHECK (evenement IN ('posee', 'raccourcie', 'close', 'annulee')),
    fin_avant DATE,
    fin_apres DATE,
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_asd_dispense_version_fk FOREIGN KEY (etablissement_id, dispense_id)
        REFERENCES ent_asd_dispense (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_asd_dispense_version_idx ON ent_asd_dispense_version (etablissement_id, dispense_id, cree_le);

-- Les demandes de dispense réutilisent `ent_asd_demande` (type `dispense`, réservé par AS3) : portée et libellé en plus.
ALTER TABLE ent_asd_demande ADD COLUMN IF NOT EXISTS portee TEXT CHECK (portee IS NULL OR portee IN ('matiere', 'cours'));
ALTER TABLE ent_asd_demande ADD COLUMN IF NOT EXISTS matiere_id UUID;
ALTER TABLE ent_asd_demande ADD COLUMN IF NOT EXISTS cours_id UUID;
ALTER TABLE ent_asd_demande ADD COLUMN IF NOT EXISTS intitule TEXT CHECK (intitule IS NULL OR length(btrim(intitule)) BETWEEN 1 AND 80);
ALTER TABLE ent_asd_demande ADD COLUMN IF NOT EXISTS dispense_id UUID;

SELECT ent_rls_poser(ARRAY['ent_asd_dispense', 'ent_asd_dispense_version']);
