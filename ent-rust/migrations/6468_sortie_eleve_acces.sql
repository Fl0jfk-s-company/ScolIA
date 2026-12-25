-- 6468 — Socle 27, branchement de la sortie d'un élève (RGP-171 à RGP-174 ; S-545, S-546 ; `docs/socles/27_G12_LIVRAISON.md`).
--
-- Après la sortie, l'accès de l'élève et celui de sa famille restent ouverts un temps réglable, puis se ferment ; un retour
-- les rouvre tels quels. L'argent n'est pas concerné : un payeur garde ses factures. Additive et rejouable (après 6456).

-- ───────────────────────── 1. Réglage de l'établissement ─────────────────────────
-- Absence de ligne = valeurs par défaut. 0 = le jour de la sortie.
CREATE TABLE IF NOT EXISTS public.cons_reglage_sortie (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_eleve_mois SMALLINT NOT NULL DEFAULT 3 CHECK (compte_eleve_mois BETWEEN 0 AND 24),
    acces_famille_mois SMALLINT NOT NULL DEFAULT 3 CHECK (acces_famille_mois BETWEEN 0 AND 24),
    prevenir_famille BOOLEAN NOT NULL DEFAULT true,
    modifie_par UUID NOT NULL REFERENCES public.ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ───────────────────────── 2. Sortie : deux dates de fermeture ─────────────────────────
ALTER TABLE public.cons_sortie
    -- `acces_ferme_le` ferme le compte de l'élève ; `famille_ferme_le` l'accès de la famille (NULL : jamais automatiquement).
    ADD COLUMN IF NOT EXISTS famille_ferme_le DATE,
    ADD COLUMN IF NOT EXISTS famille_fermee_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS prevenance_requise BOOLEAN NOT NULL DEFAULT true,
    -- Dates choisies à la main : plus jamais recalculées.
    ADD COLUMN IF NOT EXISTS dates_par_compte_id UUID REFERENCES public.ent_user (id),
    ADD COLUMN IF NOT EXISTS dates_motif TEXT,
    ADD COLUMN IF NOT EXISTS reintegre_origine TEXT;

ALTER TABLE public.cons_sortie DROP CONSTRAINT IF EXISTS cons_sortie_famille_date;
ALTER TABLE public.cons_sortie ADD CONSTRAINT cons_sortie_famille_date
    CHECK (famille_ferme_le IS NULL OR famille_ferme_le >= sortie_le);
ALTER TABLE public.cons_sortie DROP CONSTRAINT IF EXISTS cons_sortie_dates_main;
ALTER TABLE public.cons_sortie ADD CONSTRAINT cons_sortie_dates_main CHECK (
    (dates_par_compte_id IS NULL) = (dates_motif IS NULL)
    AND (dates_motif IS NULL OR length(btrim(dates_motif)) BETWEEN 3 AND 500));
ALTER TABLE public.cons_sortie DROP CONSTRAINT IF EXISTS cons_sortie_appliquee_complete;
ALTER TABLE public.cons_sortie ADD CONSTRAINT cons_sortie_appliquee_complete CHECK (
    etat <> 'appliquee'
    OR ((famille_prevenue_le IS NOT NULL OR NOT prevenance_requise)
        AND diffusions_coupees_le IS NOT NULL AND compte_desactive_le IS NOT NULL
        AND (famille_ferme_le IS NULL OR famille_fermee_le IS NOT NULL)));
-- Un retour constaté par le système (nouvelle scolarisation) n'a pas d'auteur ; un retour décidé par une personne en a un.
ALTER TABLE public.cons_sortie DROP CONSTRAINT IF EXISTS cons_sortie_reintegration_coherente;
ALTER TABLE public.cons_sortie ADD CONSTRAINT cons_sortie_reintegration_coherente CHECK (
    (etat = 'reintegre') = (reintegre_le IS NOT NULL)
    AND (reintegre_le IS NULL) = (reintegre_motif IS NULL)
    AND (reintegre_origine IS NULL OR (reintegre_origine = 'systeme' AND reintegre_le IS NOT NULL))
    AND (reintegre_par_compte_id IS NOT NULL) = (reintegre_le IS NOT NULL AND reintegre_origine IS NULL));

-- Une conservation intermédiaire fermée par un retour constaté par le système n'a pas d'auteur non plus.
ALTER TABLE public.cons_intermediaire DROP CONSTRAINT IF EXISTS cons_intermediaire_rendu_coherent;
ALTER TABLE public.cons_intermediaire ADD CONSTRAINT cons_intermediaire_rendu_coherent CHECK (
    (rendu_le IS NULL AND rendu_par_compte_id IS NULL AND rendu_motif IS NULL)
    OR (rendu_le IS NOT NULL AND rendu_motif IS NOT NULL));

-- De même pour un objet sorti d'un lot par ce retour.
ALTER TABLE public.cons_lot_objet DROP CONSTRAINT IF EXISTS cons_lot_objet_retrait_coherent;
ALTER TABLE public.cons_lot_objet ADD CONSTRAINT cons_lot_objet_retrait_coherent CHECK (
    (retire_le IS NULL) = (retire_motif IS NULL) AND (retire_le IS NOT NULL OR retire_par_compte_id IS NULL));

-- Élève auquel se rattache un objet suivi (dossier, facture…) : son gel et son retour s'étendent à cet objet.
ALTER TABLE public.cons_echeance ADD COLUMN IF NOT EXISTS eleve_id UUID;
UPDATE public.cons_echeance SET eleve_id = objet_id WHERE objet_type = 'eleve' AND eleve_id IS NULL;
CREATE INDEX IF NOT EXISTS cons_echeance_eleve_idx
    ON public.cons_echeance (etablissement_id, eleve_id) WHERE eleve_id IS NOT NULL;

-- ───────────────────────── 3. Compte de l'élève : l'adhésion se ferme avec le lien ─────────────────────────
-- Vrai si la fermeture de l'adhésion vient de la sortie : le retour ne rouvre que ce que la sortie a fermé.
ALTER TABLE public.eleve_compte_suspendu
    ADD COLUMN IF NOT EXISTS adhesion_fermee BOOLEAN NOT NULL DEFAULT false;

-- ───────────────────────── 4. Accès de la famille fermé ─────────────────────────
-- Une ligne = l'espace famille de cet enfant est fermé. Les liens eux-mêmes ne bougent pas (autorité parentale, payeur,
-- remise de l'enfant) et l'adhésion du parent reste ouverte (factures, demandes sur ses données, autres enfants).
CREATE TABLE IF NOT EXISTS public.eleve_acces_famille_ferme (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    ferme_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, eleve_id)
);

SELECT public.ent_rls_poser(ARRAY['cons_reglage_sortie', 'eleve_acces_famille_ferme']);

-- Corps de 6437, avec la fermeture après la sortie.
CREATE OR REPLACE VIEW public.ent_eleve_lien_famille WITH (security_invoker = true) AS
SELECT l.*
FROM public.ent_eleve_lien l
JOIN public.ent_personne p
  ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
WHERE l.suspendu_le IS NULL
  AND (l.date_debut IS NULL OR l.date_debut <= public.ent_aujourdhui_etab(l.etablissement_id))
  AND (l.date_fin IS NULL OR l.date_fin >= public.ent_aujourdhui_etab(l.etablissement_id))
  AND p.fusionnee_dans IS NULL
  AND NOT EXISTS (SELECT 1 FROM public.ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at))
  AND NOT EXISTS (SELECT 1 FROM public.eleve_acces_famille_ferme af
                   WHERE af.etablissement_id = l.etablissement_id AND af.eleve_id = l.eleve_id);

-- Corps de 6455, avec la fermeture après la sortie.
CREATE OR REPLACE VIEW public.ent_eleve_lien_rubrique WITH (security_invoker = true) AS
SELECT c.rubrique,
       EXISTS (SELECT 1 FROM public.ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at)) AS restreint,
       l.*
FROM public.ent_eleve_lien l
JOIN public.ent_personne p
  ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
CROSS JOIN (VALUES ('notes'), ('vie_scolaire'), ('emploi_du_temps'), ('cahier'), ('messagerie'), ('annonces'),
                   ('rendez_vous'), ('documents'), ('activites')) AS c (rubrique)
WHERE l.suspendu_le IS NULL
  AND (l.date_debut IS NULL OR l.date_debut <= public.ent_aujourdhui_etab(l.etablissement_id))
  AND (l.date_fin IS NULL OR l.date_fin >= public.ent_aujourdhui_etab(l.etablissement_id))
  AND p.fusionnee_dans IS NULL
  AND NOT EXISTS (SELECT 1 FROM public.eleve_acces_famille_ferme af
                   WHERE af.etablissement_id = l.etablissement_id AND af.eleve_id = l.eleve_id)
  AND public.ent_lien_rubrique_ouverte(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at, l.autorite_parentale,
                                       c.rubrique,
                                       CASE c.rubrique WHEN 'notes' THEN l.peut_voir_notes
                                                       WHEN 'vie_scolaire' THEN l.peut_voir_vs ELSE true END);

-- Santé et suivi psychologique : corps de 6437, même fermeture.
CREATE OR REPLACE FUNCTION public.ent_san_famille_autorisee(p_etab UUID, p_compte UUID, p_eleve UUID)
RETURNS BOOLEAN
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (
           SELECT 1 FROM public.ent_eleve_lien_actif l
            WHERE l.etablissement_id = p_etab AND l.user_id = p_compte AND l.eleve_id = p_eleve
              AND (CASE WHEN public.ent_internat_eleve_majeur(p_etab, p_eleve, public.ent_aujourdhui_etab(p_etab))
                        THEN EXISTS (SELECT 1 FROM public.ent_san_acces_majeur m
                                      WHERE m.etablissement_id = p_etab AND m.eleve_id = p_eleve
                                        AND m.user_id = p_compte AND m.revoque_le IS NULL)
                        ELSE l.autorite_parentale END)
              AND NOT EXISTS (SELECT 1 FROM public.ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id,
                                                                          l.created_at, now(), true)))
       AND NOT EXISTS (SELECT 1 FROM public.eleve_acces_famille_ferme af
                        WHERE af.etablissement_id = p_etab AND af.eleve_id = p_eleve)
$$;

-- ───────────────────────── 5. Diffusions coupées ─────────────────────────
-- Seuls les avis de la vie quotidienne s'arrêtent. Continuent : l'argent, les décisions et documents, les examens, la
-- procédure disciplinaire, les messages écrits par une personne, les demandes sur les données, l'avis de sortie lui-même.
CREATE OR REPLACE FUNCTION public.ent_diffusion_essentielle(p_kind TEXT) RETURNS BOOLEAN
LANGUAGE sql IMMUTABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT p_kind ~ '^(sortie_acces|rgpd|droits|fin|fac|facture|facturation|quittance|avoir|relance|paiement|paiements|compta|regie|bourse|bulletin|livret|document|documents|doc|certificat|exeat|attestation|diplome|examens|postbac_bts|discipline|sanction|messagerie|correction|inscription|reinscription|acces|compte|securite)([._]|$)'
$$;

CREATE OR REPLACE FUNCTION public.ent_diffusion_coupee(p_etab UUID, p_eleve UUID, p_kind TEXT, p_user UUID) RETURNS BOOLEAN
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (SELECT 1 FROM public.eleve_diffusion_coupee c
                    WHERE c.etablissement_id = p_etab AND c.eleve_id = p_eleve)
       AND NOT public.ent_diffusion_essentielle(p_kind)
       -- Le personnel reçoit toujours : seuls l'élève et ses proches sont visés (`p_user` NULL : adresse d'un proche).
       AND (p_user IS NULL
            OR EXISTS (SELECT 1 FROM public.ent_eleve_lien l
                        WHERE l.etablissement_id = p_etab AND l.eleve_id = p_eleve AND l.user_id = p_user)
            OR EXISTS (SELECT 1 FROM public.ent_eleve_compte ec
                        WHERE ec.etablissement_id = p_etab AND ec.eleve_id = p_eleve AND ec.user_id = p_user)
            OR EXISTS (SELECT 1 FROM public.eleve_compte_suspendu es
                        WHERE es.etablissement_id = p_etab AND es.eleve_id = p_eleve AND es.user_id = p_user))
$$;

-- Garde commune à tous les émetteurs, y compris ceux qui écrivent la notification sans passer par la brique : la ligne
-- n'est pas créée.
CREATE OR REPLACE FUNCTION public.ent_trg_notification_diffusion_coupee() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF public.ent_diffusion_coupee(NEW.etablissement_id, NEW.eleve_id, NEW.kind, NEW.destinataire_user_id) THEN
        RETURN NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE OR REPLACE TRIGGER ent_notification_diffusion_coupee_trg
    BEFORE INSERT ON public.ent_notification
    FOR EACH ROW WHEN (NEW.eleve_id IS NOT NULL) EXECUTE FUNCTION public.ent_trg_notification_diffusion_coupee();
CREATE OR REPLACE TRIGGER ent_notification_envoi_diffusion_coupee_trg
    BEFORE INSERT ON public.ent_notification_envoi
    FOR EACH ROW WHEN (NEW.eleve_id IS NOT NULL) EXECUTE FUNCTION public.ent_trg_notification_diffusion_coupee();
