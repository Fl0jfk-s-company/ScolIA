-- Socle 8, lot N8 (preuves, escalade, explications) — migration 3809 : trace en ajout seul des étapes de preuve d'un avis
-- (remis, ouvert, lu, accusé, prise de connaissance par lien, escalade, correction), corrections d'avis déjà remis (CN-02) et vue
-- publiée de l'état des destinataires (lecture par les autres briques et le pilotage).
-- Réf. : docs/socles/08_NOTIFICATIONS.md §8.2, §9.2 (lu quelque part = lu partout), §9.5, R-N11, R-N52, R-N71, NTF-02, NTF-03, NTF-06, NTF-08.
--
-- Additive et rejouable. Aucune donnée semi-structurée (D-036), aucun texte libre : des codes fermés. La trace n'a volontairement
-- AUCUNE clé étrangère vers le destinataire (une clé en cascade déclencherait l'interdiction de suppression) ; sa purge relève du lot N13.

CREATE TABLE IF NOT EXISTS public.ent_ntf_trace (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    avis_id UUID NOT NULL,
    destinataire_id UUID NOT NULL,
    evenement TEXT NOT NULL CHECK (evenement IN
        ('ouvert', 'lu', 'accuse', 'prise_de_connaissance', 'escalade', 'corrige')),
    canal TEXT CHECK (canal IS NULL OR canal IN ('inapp', 'push', 'email', 'sms', 'lien', 'courrier', 'appel')),
    -- Notification effective (R-N71) : vrai seulement si la preuve vaut aussi pour un contenu C2 ou plus.
    effectif BOOLEAN NOT NULL DEFAULT false,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_ntf_trace_dest_idx ON public.ent_ntf_trace (etablissement_id, destinataire_id, cree_le);
CREATE INDEX IF NOT EXISTS ent_ntf_trace_avis_idx ON public.ent_ntf_trace (etablissement_id, avis_id, cree_le);

CREATE OR REPLACE FUNCTION public.ent_trg_ntf_trace_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_ntf_trace_ajout_seul ON public.ent_ntf_trace;
CREATE TRIGGER ent_ntf_trace_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_ntf_trace
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ntf_trace_ajout_seul();
DROP TRIGGER IF EXISTS ent_ntf_trace_sans_truncate ON public.ent_ntf_trace;
CREATE TRIGGER ent_ntf_trace_sans_truncate BEFORE TRUNCATE ON public.ent_ntf_trace
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ntf_trace_ajout_seul();

-- Une correction par avis (CN-02) : l'avis initial reste lisible, la correction s'y ajoute.
CREATE TABLE IF NOT EXISTS public.ent_ntf_correction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    avis_id UUID NOT NULL,
    motif_code TEXT NOT NULL CHECK (motif_code IN ('presente', 'erreur_de_saisie', 'retard_enregistre', 'decision_modifiee')),
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ntf_correction_avis_uq UNIQUE (avis_id),
    CONSTRAINT ent_ntf_correction_avis_cfk FOREIGN KEY (etablissement_id, avis_id)
        REFERENCES public.ent_ntf_avis (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_ntf_trace', 'ent_ntf_correction']);

-- Vue publiée (§19, 3809) : état d'un avis par destinataire retenu, sans contenu ni coordonnée.
-- Les appelants (accueil, direction) appliquent eux-mêmes le droit de voir selon la sensibilité ; la vue n'accorde rien.
CREATE OR REPLACE VIEW public.ent_ntf_etat_v WITH (security_invoker = true) AS
SELECT d.etablissement_id, d.avis_id, a.nature, a.eleve_id, d.id AS destinataire_id, d.compte_id,
       d.statut, d.notifie_le, d.ouvert_le, d.lu_le, d.accuse_le, a.sensibilite, a.statut AS avis_statut
  FROM public.ent_ntf_destinataire d
  JOIN public.ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
 WHERE d.retenu;
