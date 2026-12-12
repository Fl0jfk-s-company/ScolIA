-- 2983 — Socle 49 (paie), lot RH2c : compléments du contrat (`docs/socles/49_PAIE.md` §9, RR-09 ; RHP-111 à 116, 121, 128, 129, 131).
-- Recrutement minimal (postes, candidats purgés à l'échéance), DPAE attestée (jamais déposée automatiquement), titres de séjour
-- (échéance seulement, jamais le numéro), lien d'embauche nominatif à usage unique (jeton jamais stocké en clair).
-- Le registre unique du personnel est DÉRIVÉ des contrats (aucune table : jamais saisi deux fois).
-- Aucune colonne JSON ni tableau (D-036). Additive et rejouable. Numéro hors ordre : posée en fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_rh_poste (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    intitule TEXT NOT NULL CHECK (char_length(btrim(intitule)) BETWEEN 3 AND 120),
    type_contrat TEXT NOT NULL CHECK (type_contrat IN ('cdi', 'cdd', 'alternance', 'vacation', 'autre')),
    quotite_bps INT NOT NULL CHECK (quotite_bps BETWEEN 1 AND 10000),
    ouvert_le DATE NOT NULL,
    ferme_le DATE,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_poste_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_poste_dates_chk CHECK (ferme_le IS NULL OR ferme_le >= ouvert_le)
);

-- Candidature minimale : identité et contact seulement, pas de pièce, pas de motif de refus en clair. Purgée à `purger_le` (S-4915).
CREATE TABLE IF NOT EXISTS public.ent_rh_candidat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    poste_id UUID NOT NULL,
    nom TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 100),
    prenom TEXT NOT NULL CHECK (char_length(btrim(prenom)) BETWEEN 1 AND 100),
    contact TEXT CHECK (contact IS NULL OR char_length(btrim(contact)) BETWEEN 3 AND 160),
    statut TEXT NOT NULL DEFAULT 'recu' CHECK (statut IN ('recu', 'retenu', 'non_retenu')),
    recu_le DATE NOT NULL,
    decide_par_user_id UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    -- Conservation limitée : deux ans au plus après la réception.
    purger_le DATE NOT NULL,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_candidat_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_candidat_poste_fk FOREIGN KEY (etablissement_id, poste_id)
        REFERENCES public.ent_rh_poste (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_candidat_purge_chk CHECK (purger_le > recu_le AND purger_le <= recu_le + 731),
    CONSTRAINT ent_rh_candidat_decision_chk CHECK ((statut = 'recu') = (decide_le IS NULL AND decide_par_user_id IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_rh_candidat_purge_idx ON public.ent_rh_candidat (etablissement_id, purger_le);

-- DPAE attestée : saisie de l'accusé, jamais de dépôt automatique. Une par contrat, ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_rh_dpae (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    deposee_le DATE NOT NULL,
    accuse_ref TEXT NOT NULL CHECK (accuse_ref ~ '^[A-Za-z0-9][A-Za-z0-9 ._/-]{2,39}$'),
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_dpae_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_dpae_contrat_uq UNIQUE (etablissement_id, contrat_id),
    CONSTRAINT ent_rh_dpae_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_rh_contrat (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_rh_dpae_ajout_seul ON public.ent_rh_dpae;
CREATE TRIGGER ent_rh_dpae_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_rh_dpae
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_rh_dpae_sans_truncate ON public.ent_rh_dpae;
CREATE TRIGGER ent_rh_dpae_sans_truncate BEFORE TRUNCATE ON public.ent_rh_dpae
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

-- Titre de séjour : type, validité et échéance ; jamais le numéro du titre. Une ligne par titre, le plus récent fait foi.
CREATE TABLE IF NOT EXISTS public.ent_rh_titre_sejour (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    type_titre TEXT NOT NULL CHECK (type_titre IN ('carte_sejour', 'carte_resident', 'recepisse', 'autorisation_travail', 'visa_long_sejour', 'autre')),
    valable_du DATE NOT NULL,
    expire_le DATE NOT NULL,
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_titre_sejour_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_titre_sejour_dates_chk CHECK (expire_le > valable_du),
    CONSTRAINT ent_rh_titre_sejour_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_rh_titre_sejour_idx ON public.ent_rh_titre_sejour (etablissement_id, salarie_id, expire_le);

-- Lien de dossier d'embauche : nominatif, à usage unique, expirant. Seule l'empreinte du jeton est conservée.
CREATE TABLE IF NOT EXISTS public.ent_rh_embauche_lien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    jeton_hash TEXT NOT NULL CHECK (jeton_hash ~ '^[0-9a-f]{64}$'),
    expire_le TIMESTAMPTZ NOT NULL,
    utilise_le TIMESTAMPTZ,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_embauche_lien_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_embauche_lien_hash_uq UNIQUE (jeton_hash),
    CONSTRAINT ent_rh_embauche_lien_dates_chk CHECK (expire_le > cree_le),
    CONSTRAINT ent_rh_embauche_lien_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT
);

ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
ALTER TABLE public.ent_rh_journal ADD CONSTRAINT ent_rh_journal_action_check CHECK (action IN (
    'employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse',
    'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu',
    'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee',
    'remuneration_lue', 'essai_renouvele', 'contrat_termine', 'contrat_rompu', 'terme_modifie', 'fin_annoncee',
    'compteur_declare', 'compteur_mouvement', 'regime_defini',
    'regime_engagement_propose', 'regime_engagement_confirme', 'regime_engagement_change',
    'payeur_declare', 'etat_prepare', 'etat_ligne_saisie', 'etat_arrete', 'etat_remis', 'etat_accuse', 'etat_rectifie',
    'etat_conteste', 'etat_conteste_traite', 'suivi_public_declare', 'suivi_public_maj', 'aesh_eleve_suivi',
    -- Lot RH2c.
    'poste_ouvert', 'poste_ferme', 'candidat_recu', 'candidat_decide', 'candidats_purges', 'dpae_attestee',
    'titre_sejour_saisi', 'lien_embauche_cree', 'lien_embauche_utilise', 'registre_lu'));

SELECT ent_rls_poser(ARRAY['ent_rh_poste', 'ent_rh_candidat', 'ent_rh_dpae', 'ent_rh_titre_sejour', 'ent_rh_embauche_lien']);
