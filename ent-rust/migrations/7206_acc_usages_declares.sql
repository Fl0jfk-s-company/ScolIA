-- Socle 18, lot FO5 — migration 7206 : usages déclarés des accords et incohérences
-- (`docs/socles/18_FORMULAIRES.md` §14, §27 ; FRM-211 à FRM-217, CK-64, CK-67).
--
-- Un **usage déclaré** est un usage effectif (liste transmise, image publiée…) enregistré par un socle consommateur ou, à
-- la main, par le secrétariat. Le contrôle compare chaque usage en cours au verdict calculé ; un verdict qui ne permet
-- plus l'usage ouvre une **incohérence**, traitée (usage retiré ou justifié) ou close d'elle-même quand l'accord est
-- régularisé. Rien n'est supprimé. Additif, rejouable, sans JSON.

CREATE TABLE IF NOT EXISTS ent_acc_usage_declare (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet_id UUID NOT NULL,
    usage_id UUID NOT NULL,
    sujet_eleve_id UUID,
    sujet_personne_id UUID,
    contexte_type TEXT NOT NULL CHECK (contexte_type IN ('publication_image', 'sortie_participant',
        'transmission_association', 'trombinoscope_famille', 'enregistrement_visio', 'production_publiee')),
    -- Clé du consommateur (pas de clé étrangère entre briques) ; pour une saisie à la main, celle de la saisie.
    contexte_id UUID NOT NULL,
    -- Intitulé lu par le secrétariat et par la famille concernée.
    intitule TEXT NOT NULL CHECK (char_length(btrim(intitule)) BETWEEN 1 AND 200),
    du DATE NOT NULL,
    au DATE CHECK (au IS NULL OR au >= du),
    declare_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    retire_par_user_id UUID,
    CONSTRAINT ent_acc_usage_declare_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_acc_usage_declare_sujet_chk CHECK ((sujet_eleve_id IS NULL) <> (sujet_personne_id IS NULL)),
    CONSTRAINT ent_acc_usage_declare_retrait_chk CHECK ((retire_le IS NULL) = (retire_par_user_id IS NULL)),
    CONSTRAINT ent_acc_usage_declare_objet_cfk FOREIGN KEY (etablissement_id, objet_id)
        REFERENCES ent_acc_objet (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_acc_usage_declare_usage_cfk FOREIGN KEY (etablissement_id, usage_id)
        REFERENCES ent_acc_usage (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_acc_usage_declare_actif_uq ON ent_acc_usage_declare
    (etablissement_id, usage_id, (COALESCE(sujet_eleve_id, sujet_personne_id)), contexte_type, contexte_id)
    WHERE retire_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_acc_usage_declare_objet_idx ON ent_acc_usage_declare
    (etablissement_id, objet_id) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_acc_incoherence (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    usage_declare_id UUID NOT NULL,
    verdict TEXT NOT NULL CHECK (verdict IN
        ('refuse', 'en_attente', 'desaccord', 'expire', 'a_renouveler', 'protege', 'inconnu')),
    detecte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    traite_le TIMESTAMPTZ,
    traite_par_user_id UUID,
    issue TEXT CHECK (issue IN ('retire', 'justifie', 'regularise')),
    justification TEXT CHECK (justification IS NULL OR char_length(btrim(justification)) BETWEEN 5 AND 500),
    CONSTRAINT ent_acc_incoherence_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_acc_incoherence_traitee_chk CHECK ((traite_le IS NULL) = (issue IS NULL)),
    CONSTRAINT ent_acc_incoherence_justifiee_chk CHECK ((issue = 'justifie') IS NOT TRUE OR justification IS NOT NULL),
    CONSTRAINT ent_acc_incoherence_usage_cfk FOREIGN KEY (etablissement_id, usage_declare_id)
        REFERENCES ent_acc_usage_declare (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_acc_incoherence_ouverte_uq ON ent_acc_incoherence
    (etablissement_id, usage_declare_id) WHERE traite_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_acc_usage_declare', 'ent_acc_incoherence']);
