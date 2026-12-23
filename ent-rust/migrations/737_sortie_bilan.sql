-- 737 — Socle 42, lot V11a : bilan et clôture d'une sortie (conception 42 §12.6, §15.5, VOY-227, VOY-230, VOY-231, VOY-239).
-- Un bilan par sortie : pédagogique (texte, sans santé ni discipline nominative), incidents, coût réel saisi par la comptabilité
-- (en attendant les factures fournisseurs du socle 48). Le solde (recettes − coût réel) est calculé par le service ; son traitement
-- (excédent remboursé ou affecté, déficit pris en charge par l'établissement) est une décision tracée en ajout seul.
-- Aucun rappel aux familles (R-SV3) : le déficit n'en déclenche jamais. Additive. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_bilan (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    pedagogique TEXT CHECK (pedagogique IS NULL OR length(pedagogique) <= 8000),
    incidents TEXT CHECK (incidents IS NULL OR length(incidents) <= 4000),
    pedagogique_termine_le TIMESTAMPTZ,
    cout_reel_centimes BIGINT CHECK (cout_reel_centimes IS NULL OR cout_reel_centimes >= 0),
    cout_reel_saisi_le TIMESTAMPTZ,
    cout_reel_saisi_par_user_id UUID,
    version INTEGER NOT NULL DEFAULT 1,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_bilan_uq UNIQUE (etablissement_id, sortie_id),
    CONSTRAINT ent_sortie_bilan_cout_ck CHECK ((cout_reel_centimes IS NULL) = (cout_reel_saisi_le IS NULL)),
    CONSTRAINT ent_sortie_bilan_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_sortie_bilan_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('excedent_rembourse', 'excedent_affecte', 'deficit_etablissement')),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    motif TEXT CHECK (motif IS NULL OR length(motif) <= 1000),
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decide_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_bilan_decision_uq UNIQUE (etablissement_id, sortie_id),
    CONSTRAINT ent_sortie_bilan_decision_motif_ck CHECK (type <> 'excedent_affecte' OR length(btrim(coalesce(motif, ''))) >= 1),
    CONSTRAINT ent_sortie_bilan_decision_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);

DROP TRIGGER IF EXISTS ent_sortie_bilan_decision_immuable ON ent_sortie_bilan_decision;
CREATE TRIGGER ent_sortie_bilan_decision_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_bilan_decision
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sortie_bilan', 'ent_sortie_bilan_decision']);
