//! Socle 29 (portails), lot P1 : la page « Aujourd'hui » de chaque profil, composée côté serveur
//! à partir des ports **existants** (`docs/socles/29_PORTAILS.md` §9, §24 lot P1 ; D-034).
//!
//! * **Aucune donnée propre, aucun index** : lectures directes des services propriétaires, qui
//!   appliquent eux-mêmes leurs droits (lien famille, moteur D-017, cloisonnement établissement,
//!   `TenantTx`). Le portail ne contourne jamais un contrôle : un service qui répond
//!   `Forbidden` fait **disparaître** la tuile (DP-06), il ne l'affiche pas en erreur.
//! * **Une source pas encore codée n'a pas de tuile** ; une source en erreur ou hors délai donne
//!   une tuile `indisponible` sans faire tomber la page (R-PO12).
//! * **Minimisation** (§15.3) : titres neutres, compteurs plutôt que listes de noms, jamais de
//!   motif ni de note (les notes restent « sur geste », DP-03) ; un responsable sans exercice de
//!   l'autorité parentale ne reçoit aucune tâche de décision (R-PO8).
//! * Le jour vient de l'appelant (`maintenant`, heure de l'établissement) : aucune horloge ici.

use crate::portail_alerte::{AlerteSocle14, CONSIGNE_ELEVE, CONSIGNE_FAMILLE};
use crate::portail_modes::{self as modes, PortAlerte, Public};
use crate::service::{EntDbError, PgEnt};
use crate::structure_calendrier::{calendrier, Cible, Jour};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use domain_eleve::EdtExceptionKind;
use ent_auth::{Action, Role};
use ent_types::afaire::MENTION_ABSENCES_EN_ATTENTE;
use ent_types::portail::{
    repartir_bandeaux, ActionPortail, Bandeau, EtatTuile, GraviteBandeau, LignePortail,
    ModePortail, PortailAujourdhui, ProfilPortail, TonLigne, TuilePortail,
};
use ent_types::portail_langue::{traduire, traduire_page};
use ent_types::portail_perso::{composer, rendre_discret, EtapeResume, ResumePortail};
use std::future::Future;
use std::time::Duration;
use uuid::Uuid;

/// Budget de temps d'une source (R-PO12) : au-delà, la tuile est « indisponible ».
const BUDGET_SOURCE: Duration = Duration::from_millis(2500);
/// Nombre de lignes affichées par tuile (la suite est derrière le lien).
const MAX_LIGNES: usize = 5;

/// Résultat d'une source : `Ok(None)` = pas de tuile (rien à proposer à ce profil).
pub(crate) type Source = Result<Option<TuilePortail>, EntDbError>;

/// Applique le budget de temps et traduit les erreurs : `Forbidden` → tuile absente (jamais
/// une tuile d'erreur 403), autre erreur ou délai → tuile « indisponible ».
async fn avec_budget<F>(code: &str, titre: &str, largeur: u8, f: F) -> Option<TuilePortail>
where
    F: Future<Output = Source>,
{
    match tokio::time::timeout(BUDGET_SOURCE, f).await {
        Ok(Ok(t)) => t,
        Ok(Err(EntDbError::Forbidden)) => None,
        Ok(Err(_)) | Err(_) => Some(TuilePortail::indisponible(code, titre, largeur)),
    }
}

pub(crate) fn pluriel(n: i64, singulier: &str, pluriel: &str) -> String {
    if n > 1 {
        format!("{n} {pluriel}")
    } else {
        format!("{n} {singulier}")
    }
}

fn hhmm(h: chrono::NaiveTime) -> String {
    h.format("%H:%M").to_string()
}

pub(crate) fn action(libelle: &str, lien: &str) -> Option<ActionPortail> {
    Some(ActionPortail {
        libelle: libelle.to_string(),
        lien: lien.to_string(),
    })
}

/// Tuile « chiffre » : un compteur actionnable, vide si zéro.
pub(crate) fn tuile_compteur(
    code: &str,
    titre: &str,
    largeur: u8,
    n: i64,
    (un, plusieurs): (&str, &str),
    vide: &str,
    act: Option<ActionPortail>,
) -> TuilePortail {
    let mut t = TuilePortail::nouvelle(code, titre, largeur);
    t.nombre = Some(n);
    if n > 0 {
        t.etat = EtatTuile::Ok;
        t.principal = Some(pluriel(n, un, plusieurs));
        t.action = act;
    } else {
        t.principal = Some(vide.to_string());
    }
    t
}

/// Profil d'accueil d'un rôle de base.
pub fn profil_du_role(role: Role) -> ProfilPortail {
    match role {
        Role::Parent => ProfilPortail::Famille,
        Role::Eleve => ProfilPortail::Eleve,
        Role::Prof => ProfilPortail::Professeur,
        Role::Cpe => ProfilPortail::VieScolaire,
        Role::Accueil => ProfilPortail::Accueil,
        Role::Administratif => ProfilPortail::Secretariat,
        Role::Direction | Role::Admin => ProfilPortail::Direction,
        Role::Compta => ProfilPortail::Comptabilite,
        Role::Infirmerie | Role::Psy | Role::Personnel => ProfilPortail::Personnel,
    }
}

/// Raison de la place d'une tâche, en clair.
fn pourquoi(t: &ent_types::afaire::TacheAfaire, jour: NaiveDate) -> String {
    use ent_types::afaire::PrioriteAfaire;
    let echeance = t
        .echeance_le
        .map(|e| crate::assiduite::heure_paris(e).date());
    match (t.priorite, echeance) {
        (PrioriteAfaire::Bloquante, _) => "bloque une autre démarche".into(),
        (_, Some(d)) if d < jour => "en retard".into(),
        (_, Some(d)) if d == jour => "pour aujourd'hui".into(),
        (_, Some(d)) => format!("avant le {}", modes::date_longue(d)),
        (PrioriteAfaire::Information, None) => "pour information".into(),
        _ => "sans date limite".into(),
    }
}

impl PgEnt {
    /// `GET /portail/aujourdhui` : la page d'accueil de l'acteur, sous ses droits.
    /// `maintenant` : heure locale de l'établissement ([`PgEnt::maintenant_local`]).
    pub async fn portail_aujourdhui(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        maintenant: NaiveDateTime,
    ) -> Result<PortailAujourdhui, EntDbError> {
        let alerte = AlerteSocle14 {
            ent: self,
            role,
            maintenant,
        };
        self.portail_aujourdhui_avec(etablissement_id, user_id, role, maintenant, &alerte)
            .await
    }

    /// Réglages de la personne et de l'établissement ; une lecture en échec laisse l'accueil d'origine, en français.
    async fn composition_ou_defaut(
        &self,
        e: Uuid,
        u: Uuid,
        profil: ProfilPortail,
    ) -> crate::portail_perso::Composition {
        match tokio::time::timeout(BUDGET_SOURCE, self.portail_composition(e, u, profil)).await {
            Ok(Ok(c)) => c,
            _ => crate::portail_perso::Composition {
                modele: vec![],
                choix: vec![],
                raccourcis: vec![],
                liens: vec![],
                mode_discret: profil == ProfilPortail::Accueil,
                langue: "fr".into(),
            },
        }
    }

    /// Calendrier relu autour du jour (une lecture) ; `None` si la lecture échoue ou dépasse son budget :
    /// l'accueil reste alors ordinaire, sans bandeau (jamais de page en erreur pour un calendrier lent).
    async fn jours_autour(&self, e: Uuid, jour: NaiveDate) -> Option<Vec<Jour>> {
        let (du, au) = modes::fenetre(jour);
        let lecture = async {
            let mut t = crate::TenantTx::begin(self.pool(), e)
                .await
                .map_err(|_| EntDbError::Forbidden)?;
            let r = calendrier::jours(&mut t, e, du, au, &Cible::default()).await;
            t.commit().await.map_err(|_| EntDbError::Forbidden)?;
            r
        };
        tokio::time::timeout(BUDGET_SOURCE, lecture)
            .await
            .ok()?
            .ok()
    }

    /// `GET /portail/aujourdhui` avec un port d'alerte explicite (tests, labo, futur socle 14).
    pub async fn portail_aujourdhui_avec(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        maintenant: NaiveDateTime,
        alerte: &dyn PortAlerte,
    ) -> Result<PortailAujourdhui, EntDbError> {
        let base = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let profil = profil_du_role(base);
        let jour = maintenant.date();
        let (e, u, r) = (etablissement_id, user_id, role);
        let public = Public::du_role(base);

        // Alerte (socle 14) : elle prime sur tout. La page entière devient la page d'alerte, sans autre tuile.
        let mut bandeaux: Vec<Bandeau> = Vec::new();
        match tokio::time::timeout(BUDGET_SOURCE, alerte.alerte_en_cours(e)).await {
            Ok(Ok(Some(a))) if a.oubliee => {
                if public != Public::Famille {
                    bandeaux.push(modes::bandeau_alerte_oubliee());
                }
            }
            Ok(Ok(Some(mut a))) if public != Public::Famille || a.pour_familles => {
                match profil {
                    ProfilPortail::Famille => a.consigne = CONSIGNE_FAMILLE.into(),
                    ProfilPortail::Eleve => a.consigne = CONSIGNE_ELEVE.into(),
                    _ => {}
                }
                let page = modes::page_alerte(alerte, e, u, public, &a).await;
                let (bandeaux, bandeaux_replies) =
                    repartir_bandeaux(vec![modes::bandeau_alerte(&a)]);
                let mut p = PortailAujourdhui::vide(profil, jour, vec![]);
                p.mode = ModePortail::Alerte;
                p.bandeaux = bandeaux;
                p.bandeaux_replies = bandeaux_replies;
                p.alerte = Some(page);
                return Ok(p);
            }
            Ok(Ok(_)) => {}
            Ok(Err(_)) | Err(_) => bandeaux.push(modes::bandeau_alerte_indisponible()),
        }

        let jours = self.jours_autour(e, jour).await;
        let mode = jours.as_deref().map_or(ModePortail::Ordinaire, |j| {
            modes::calculer_mode(j, jour, public)
        });

        let mut tuiles: Vec<TuilePortail> = match profil {
            ProfilPortail::Famille => {
                let (enfants, a_faire, messages, annonces, notes, sorties) = tokio::join!(
                    avec_budget(
                        "edt.enfants",
                        "Aujourd'hui",
                        8,
                        self.tuile_famille_edt(e, u, r, jour)
                    ),
                    avec_budget(
                        "afaire.famille",
                        "À faire",
                        4,
                        self.tuile_famille_a_faire(e, u, r)
                    ),
                    avec_budget(
                        "messagerie.non_lus",
                        "Messages",
                        4,
                        self.tuile_messages(e, u, r)
                    ),
                    avec_budget(
                        "annonces.une",
                        "À la une",
                        8,
                        self.tuile_annonces_famille(e, u, r)
                    ),
                    avec_budget(
                        "notes.geste",
                        "Dernières notes",
                        4,
                        self.tuile_famille_notes(e, u, r)
                    ),
                    avec_budget(
                        "sorties.famille",
                        "Sortie à venir",
                        4,
                        self.tuile_sorties(e, u, r)
                    ),
                );
                [a_faire, enfants, messages, annonces, sorties, notes]
                    .into_iter()
                    .flatten()
                    .collect()
            }
            ProfilPortail::Eleve => {
                let (edt, messages, annonces, notes, sorties) = tokio::join!(
                    avec_budget(
                        "edt.journee",
                        "Aujourd'hui",
                        8,
                        self.tuile_eleve_edt(e, u, r, jour)
                    ),
                    avec_budget(
                        "messagerie.non_lus",
                        "Messages",
                        4,
                        self.tuile_messages(e, u, r)
                    ),
                    avec_budget(
                        "annonces.une",
                        "À la une",
                        8,
                        self.tuile_annonces_eleve(e, u, r)
                    ),
                    avec_budget(
                        "notes.geste",
                        "Mes notes",
                        4,
                        self.tuile_eleve_notes(e, u, r)
                    ),
                    avec_budget(
                        "sorties.famille",
                        "Sortie à venir",
                        4,
                        self.tuile_sorties(e, u, r)
                    ),
                );
                [edt, messages, annonces, notes, sorties]
                    .into_iter()
                    .flatten()
                    .collect()
            }
            _ => {
                // Personnels : chaque tuile est conditionnée par son droit (D-017), pas par le
                // rôle fixe (DP-04) ; un service qui refuse retire la tuile.
                let (
                    journee,
                    vs,
                    accueil,
                    inscriptions,
                    propositions,
                    protections,
                    rh,
                    messages,
                    annonces,
                    anniversaires,
                ) = tokio::join!(
                    avec_budget(
                        "edt.journee",
                        "Ma journée",
                        8,
                        self.tuile_prof_journee(e, u, r, jour)
                    ),
                    avec_budget(
                        "vs.jour",
                        "Vie scolaire du jour",
                        8,
                        self.tuile_vs_jour(e, u, r, maintenant)
                    ),
                    avec_budget("accueil.absence", "Accueil", 4, self.tuile_accueil(e, u, r)),
                    avec_budget(
                        "inscriptions.instruire",
                        "Inscriptions à instruire",
                        4,
                        self.tuile_inscriptions(e, u, r)
                    ),
                    avec_budget(
                        "eleves.propositions",
                        "Coordonnées à valider",
                        4,
                        self.tuile_propositions(e, u, r)
                    ),
                    avec_budget(
                        "direction.protections",
                        "Protections à confirmer",
                        4,
                        self.tuile_protections(e, u, r)
                    ),
                    avec_budget(
                        "personnels.absences",
                        "Personnels absents",
                        4,
                        self.tuile_absences_personnels(e, r, jour, base)
                    ),
                    avec_budget(
                        "messagerie.non_lus",
                        "Messages",
                        4,
                        self.tuile_messages(e, u, r)
                    ),
                    avec_budget(
                        "annonces.une",
                        "À la une",
                        8,
                        self.tuile_annonces_personnel(e, u, r)
                    ),
                    avec_budget(
                        "anniversaires.semaine",
                        "Anniversaires",
                        4,
                        self.tuile_anniversaires(e, u, r, jour)
                    ),
                );
                // Pilotage (direction, comptabilité, secrétariat) : tuiles des modules récents, chacune sous
                // le droit d'établissement de son module (`portail_direction.rs`).
                let pilotage: Vec<Option<TuilePortail>> = if matches!(
                    profil,
                    ProfilPortail::Direction
                        | ProfilPortail::Comptabilite
                        | ProfilPortail::Secretariat
                ) {
                    let (
                        achats,
                        factures,
                        lots,
                        recouvrement,
                        paie,
                        bourses,
                        examens,
                        postbac,
                        batiment,
                    ) = tokio::join!(
                        avec_budget(
                            "compta.achats",
                            "Achats à valider",
                            4,
                            self.tuile_achats_a_valider(e, u, r)
                        ),
                        avec_budget(
                            "compta.factures",
                            "Factures fournisseurs",
                            4,
                            self.tuile_factures_fournisseurs(e, u, r)
                        ),
                        avec_budget(
                            "paiements.lots",
                            "Paiements fournisseurs",
                            4,
                            self.tuile_lots_paiement(e, u, r)
                        ),
                        avec_budget(
                            "paiements.recouvrement",
                            "Paiements des familles",
                            4,
                            self.tuile_recouvrement(e, u, r, jour)
                        ),
                        avec_budget(
                            "paie.suivi",
                            "Paie et RH",
                            4,
                            self.tuile_paie_rh(e, u, r, jour)
                        ),
                        avec_budget(
                            "bourses.instruction",
                            "Bourses",
                            4,
                            self.tuile_bourses(e, u, r)
                        ),
                        avec_budget("examens.suivi", "Examens", 4, self.tuile_examens(e, u, r)),
                        avec_budget(
                            "postbac.alertes",
                            "Apprentissage et post-bac",
                            4,
                            self.tuile_postbac_alertes(e, u, r)
                        ),
                        avec_budget(
                            "batiment.echeances",
                            "Bâtiment",
                            4,
                            self.tuile_batiment(e, u, r, jour)
                        ),
                    );
                    vec![
                        achats,
                        factures,
                        lots,
                        recouvrement,
                        paie,
                        bourses,
                        examens,
                        postbac,
                        batiment,
                    ]
                } else {
                    Vec::new()
                };
                [
                    vs,
                    journee,
                    accueil,
                    inscriptions,
                    propositions,
                    protections,
                    rh,
                ]
                .into_iter()
                .chain(pilotage)
                .chain([messages, annonces, anniversaires])
                .flatten()
                .collect()
            }
        };
        if let Some(j) = jours.as_deref() {
            if let Some(auj) = j.iter().find(|x| x.date == jour) {
                let demain = j
                    .iter()
                    .find(|x| x.date == jour + chrono::Duration::days(1));
                bandeaux.extend(modes::bandeaux_calendrier(auj, demain, public));
            }
            let (en_tete, retirees) = modes::effets_du_mode(mode, j, jour, public);
            tuiles.retain(|t| !retirees.contains(&t.code.as_str()));
            tuiles.splice(0..0, en_tete);
        }
        let (rappels, annee_finie, conseil, bandeaux_perso, reglages) = tokio::join!(
            avec_budget(
                "rappels.miens",
                "Mes rappels",
                4,
                self.tuile_rappels(e, u, r, jour)
            ),
            self.annee_terminee(e, jour),
            self.conseil_proche(e, u, base, jour),
            self.bandeaux_personnel(e, u, r, public, jour),
            self.composition_ou_defaut(e, u, profil),
        );
        tuiles.extend(rappels);
        bandeaux.extend(bandeaux_perso);
        let (mode, tuile_mode) = modes::mode_affine(mode, annee_finie.as_deref(), conseil.as_ref());
        tuiles.splice(0..0, tuile_mode);

        let (bandeaux, bandeaux_replies) = repartir_bandeaux(bandeaux);
        let mut page = PortailAujourdhui::vide(
            profil,
            jour,
            composer(tuiles, &reglages.modele, &reglages.choix),
        );
        page.mode = mode;
        page.bandeaux = bandeaux;
        page.bandeaux_replies = bandeaux_replies;
        page.raccourcis = reglages.raccourcis;
        page.liens = reglages.liens;
        page.mode_discret = reglages.mode_discret;
        traduire_page(&reglages.langue, &mut page);
        Ok(page)
    }

    /// Applique ou lève le mode discret d'une page déjà composée (poste partagé, bouton « Afficher le détail »).
    pub fn portail_discretion(page: &mut PortailAujourdhui, discret: bool) {
        page.mode_discret = discret;
        if discret {
            rendre_discret(page);
            for t in &mut page.tuiles {
                if let Some(p) = &mut t.principal {
                    *p = traduire(&page.langue, p);
                }
            }
        }
    }

    /// Année scolaire courante déjà finie, sans année suivante ouverte : son libellé. Une lecture en échec ne dit rien.
    async fn annee_terminee(&self, e: Uuid, jour: NaiveDate) -> Option<String> {
        let mut tx = crate::TenantTx::begin(self.pool(), e).await.ok()?;
        sqlx::query_scalar(
            "SELECT a.libelle FROM ent_annee_scolaire a
              WHERE a.etablissement_id = $1 AND a.courante AND a.date_fin < $2",
        )
        .bind(e)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .ok()?
    }

    /// Prochain conseil de classe (sept jours) d'une classe où le professeur enseigne.
    async fn conseil_proche(
        &self,
        e: Uuid,
        u: Uuid,
        base: Role,
        jour: NaiveDate,
    ) -> Option<(String, NaiveDate)> {
        if base != Role::Prof {
            return None;
        }
        let mut tx = crate::TenantTx::begin(self.pool(), e).await.ok()?;
        sqlx::query_as(
            "SELECT cl.libelle, (c.debut AT TIME ZONE COALESCE((SELECT z.fuseau FROM ent_etablissement_parametre z WHERE z.etablissement_id = $1), 'Europe/Paris'))::date
               FROM cns_conseil c
               JOIN ent_classe cl ON cl.etablissement_id = c.etablissement_id AND cl.id = c.classe_id
              WHERE c.etablissement_id = $1 AND c.etat IN ('planifie', 'prepare')
                AND (c.debut AT TIME ZONE COALESCE((SELECT z.fuseau FROM ent_etablissement_parametre z WHERE z.etablissement_id = $1), 'Europe/Paris'))::date BETWEEN $3 AND $3 + 7
                AND EXISTS (SELECT 1 FROM ent_service_enseignement s
                             WHERE s.etablissement_id = $1 AND s.prof_user_id = $2 AND s.classe_id = c.classe_id)
              ORDER BY c.debut LIMIT 1",
        )
        .bind(e)
        .bind(u)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .ok()?
    }

    /// Bandeaux du personnel : remplacement en cours, SMS non partis aujourd'hui. Sans nom d'élève ni de famille.
    async fn bandeaux_personnel(
        &self,
        e: Uuid,
        u: Uuid,
        r: &str,
        public: Public,
        jour: NaiveDate,
    ) -> Vec<Bandeau> {
        let mut v = Vec::new();
        if public == Public::Famille {
            return v;
        }
        let Ok(mut tx) = crate::TenantTx::begin(self.pool(), e).await else {
            return v;
        };
        let delegations: Vec<(String, NaiveDate)> = sqlx::query_as(
            "SELECT coalesce(nullif(btrim(p.display_name), ''), 'un collègue'), d.fin
               FROM ent_delegation d JOIN ent_user p ON p.id = d.delegant_user_id
              WHERE d.etablissement_id = $1 AND d.delegue_user_id = $2 AND d.statut = 'accordee'
                AND $3 BETWEEN d.debut AND d.fin ORDER BY d.fin LIMIT 3",
        )
        .bind(e)
        .bind(u)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .unwrap_or_default();
        for (nom, fin) in delegations {
            v.push(Bandeau::nouveau(
                "personnels.remplacement",
                GraviteBandeau::Info,
                &format!(
                    "Vous agissez aussi pour {nom}, jusqu'au {}.",
                    modes::date_longue(fin)
                ),
                true,
                Some("/web/delegations"),
            ));
        }
        let echecs: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_sms_outbox
              WHERE etablissement_id = $1 AND status = 'failed'
                AND (created_at AT TIME ZONE COALESCE((SELECT z.fuseau FROM ent_etablissement_parametre z WHERE z.etablissement_id = $1), 'Europe/Paris'))::date = $2",
        )
        .bind(e)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .unwrap_or(0);
        drop(tx);
        if echecs > 0
            && self
                .a_action_etablissement(e, u, r, Action::AbsencesLire)
                .await
                .unwrap_or(false)
        {
            v.push(Bandeau::nouveau(
                "notifications.sms_non_partis",
                GraviteBandeau::Attention,
                &format!(
                    "{} aujourd'hui : ces familles ne sont pas prévenues.",
                    pluriel(echecs, "SMS n'est pas parti", "SMS ne sont pas partis")
                ),
                true,
                Some("/web/vie-scolaire"),
            ));
        }
        v
    }

    /// Mes rappels à faire ; pas de tuile tant que la personne n'en a aucun.
    async fn tuile_rappels(&self, e: Uuid, u: Uuid, r: &str, jour: NaiveDate) -> Source {
        let l = self.rappels_miens(e, u, r, jour).await?;
        let a_faire: Vec<_> = l.iter().filter(|x| !x.fait).collect();
        if a_faire.is_empty() {
            return Ok(None);
        }
        let mut t = tuile_compteur(
            "rappels.miens",
            "Mes rappels",
            4,
            a_faire.len() as i64,
            ("rappel à faire", "rappels à faire"),
            "Aucun rappel",
            action("Voir mes rappels", "/web/mes-rappels"),
        );
        t.lignes = a_faire
            .iter()
            .take(MAX_LIGNES)
            .map(|x| LignePortail {
                libelle: x.texte.clone(),
                detail: x.echeance_le.map(modes::date_longue),
                ton: if x.en_retard {
                    TonLigne::Attention
                } else {
                    TonLigne::Neutre
                },
                lien: Some("/web/mes-rappels".into()),
            })
            .collect();
        Ok(Some(t))
    }

    /// « Que dois-je faire ? » et résumé du matin (P16) : calculés à partir de l'accueil et de l'à-faire, dans l'ordre
    /// priorité puis échéance. Rien n'est inventé, chaque étape mène à son écran. Les rappels personnels n'y sont pas.
    pub async fn portail_resume(
        &self,
        e: Uuid,
        u: Uuid,
        role: &str,
        maintenant: NaiveDateTime,
    ) -> Result<ResumePortail, EntDbError> {
        let page = self.portail_aujourdhui(e, u, role, maintenant).await?;
        let taches = self.a_faire_de(e, u, role, chrono::Utc::now()).await?;
        let langue = page.langue.clone();
        let phrases = page
            .tuiles
            .iter()
            .filter(|t| t.nombre.is_some_and(|n| n > 0) && t.code != "rappels.miens")
            .filter_map(|t| t.principal.clone())
            .collect();
        let etapes = taches
            .taches
            .iter()
            .filter(|t| t.etat.est_ouvert())
            .take(10)
            .map(|t| EtapeResume {
                titre: traduire(&langue, &t.titre),
                pourquoi: pourquoi(t, maintenant.date()),
                lien: Some("/web/a-faire".into()),
            })
            .collect();
        Ok(ResumePortail {
            jour: page.jour,
            phrases,
            etapes,
        })
    }

    // ---------------------------------------------------------------------------------------
    // Transverse : messages, annonces, sorties
    // ---------------------------------------------------------------------------------------

    /// Messages non lus : **compte** de fils non lus, jamais d'objet ni d'aperçu.
    async fn tuile_messages(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let fils = self.list_fils_for_actor(e, u, r, None, false, None).await?;
        let ids: Vec<Uuid> = fils.iter().map(|f| f.id).collect();
        let non_lus = if ids.is_empty() {
            0
        } else {
            self.count_msg_non_lus_par_fils(e, u, &ids)
                .await?
                .values()
                .filter(|n| **n > 0)
                .count() as i64
        };
        Ok(Some(tuile_compteur(
            "messagerie.non_lus",
            "Messages",
            4,
            non_lus,
            ("conversation non lue", "conversations non lues"),
            "Aucun message non lu",
            action("Ouvrir la messagerie", "/web/messages"),
        )))
    }

    fn lignes_annonces(list: Vec<domain_eleve::Annonce>) -> TuilePortail {
        let mut t = TuilePortail::nouvelle("annonces.une", "À la une", 8);
        if list.is_empty() {
            t.principal = Some("Aucune annonce pour le moment".into());
            return t;
        }
        t.etat = EtatTuile::Ok;
        t.lignes = list
            .into_iter()
            .take(3)
            .map(|a| LignePortail {
                libelle: a.titre,
                detail: Some(a.created_at.format("%d/%m/%Y").to_string()),
                ton: TonLigne::Neutre,
                lien: None,
            })
            .collect();
        t
    }

    /// Familles et élèves : le texte des annonces se lit dans « Informations »
    /// ([`PgEnt::pub_fil_complet_for_actor`]).
    fn lisibles(mut t: TuilePortail) -> TuilePortail {
        for l in &mut t.lignes {
            l.lien = Some("/web/informations".into());
        }
        if !t.lignes.is_empty() {
            t.action = action("Lire les informations", "/web/informations");
        }
        t
    }

    /// Anniversaires du jour puis de la semaine (le vendredi, le week-end suit) ; pas de tuile s'il n'y a rien.
    async fn tuile_anniversaires(&self, e: Uuid, u: Uuid, r: &str, jour: NaiveDate) -> Source {
        let rang = jour.weekday().num_days_from_monday();
        let jours = if rang >= 4 { 7 - rang } else { 5 - rang };
        let a = self
            .anniversaires_for_actor(e, u, r, Some(jour), jours)
            .await?;
        let (mut lignes, mut aujourd_hui) = (Vec::new(), 0i64);
        for j in &a.jours {
            let quand = match j.date.weekday().num_days_from_monday() {
                _ if j.date == jour => None,
                5 => Some("Ce week-end · samedi"),
                6 => Some("Ce week-end · dimanche"),
                1 => Some("Cette semaine · mardi"),
                2 => Some("Cette semaine · mercredi"),
                3 => Some("Cette semaine · jeudi"),
                _ => Some("Cette semaine · vendredi"),
            };
            let personnes = j
                .eleves
                .iter()
                .map(|x| (format!("{} {}", x.prenom, x.nom), Some(x.classe.clone())))
                .chain(
                    j.personnels
                        .iter()
                        .map(|x| (format!("{} {}", x.prenom, x.nom), x.fonction.clone())),
                );
            for (nom, precision) in personnes {
                if quand.is_none() {
                    aujourd_hui += 1;
                }
                let mut l = LignePortail::simple(nom.trim().to_string());
                let detail: Vec<String> = quand
                    .map(str::to_string)
                    .into_iter()
                    .chain(precision)
                    .collect();
                l.detail = (!detail.is_empty()).then(|| detail.join(" · "));
                lignes.push(l);
            }
        }
        if lignes.is_empty() {
            return Ok(None);
        }
        let mut t = TuilePortail::nouvelle("anniversaires.semaine", "Anniversaires", 4);
        t.etat = EtatTuile::Ok;
        t.principal = Some(if aujourd_hui == 0 {
            "Aucun aujourd'hui".to_string()
        } else {
            format!("{aujourd_hui} aujourd'hui")
        });
        lignes.truncate(MAX_LIGNES);
        t.lignes = lignes;
        t.action = action("Voir la semaine", "/web/anniversaires");
        Ok(Some(t))
    }

    async fn tuile_annonces_personnel(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let list = self.list_annonces_for_actor(e, u, r, 3).await?;
        Ok(Some(Self::lignes_annonces(list)))
    }

    /// DP-01 : la famille reçoit les annonces par la route famille, **par enfant**, dédoublonnées.
    async fn tuile_annonces_famille(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let enfants = self.mes_enfants_for_parent(e, u, r).await?;
        let mut vues: Vec<domain_eleve::Annonce> = Vec::new();
        for enf in &enfants {
            for a in self
                .list_annonces_famille_for_actor(e, u, r, enf.eleve.id)
                .await?
            {
                if !vues.iter().any(|v| v.id == a.id) {
                    vues.push(a);
                }
            }
        }
        vues.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        Ok(Some(Self::lisibles(Self::lignes_annonces(vues))))
    }

    async fn tuile_annonces_eleve(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let eleve = self
            .eleve_id_for_compte(e, u)
            .await?
            .ok_or(EntDbError::Forbidden)?;
        let mut list = self.list_annonces_famille_for_actor(e, u, r, eleve).await?;
        list.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        Ok(Some(Self::lisibles(Self::lignes_annonces(list))))
    }

    /// Prochaine sortie où mon enfant (ou moi) est inscrit : projection déjà minimale du socle 42.
    async fn tuile_sorties(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let acteur = crate::ref_commun::Acteur {
            etablissement_id: e,
            user_id: u,
            role: r,
        };
        let v = self.voyages_famille(&acteur).await?;
        let mut t = TuilePortail::nouvelle("sorties.famille", "Sortie à venir", 4);
        match v.first() {
            None => t.principal = Some("Aucune sortie annoncée".into()),
            Some(s) => {
                t.etat = EtatTuile::Ok;
                t.principal = Some(s.titre.clone());
                t.lignes.push(LignePortail {
                    libelle: format!("{} · du {}", s.enfant_prenom, s.debut.format("%d/%m")),
                    detail: s.point_rendez_vous.clone(),
                    ton: TonLigne::Neutre,
                    lien: None,
                });
                t.action = action("Voir la sortie", "/web/voyages");
            }
        }
        Ok(Some(t))
    }

    // ---------------------------------------------------------------------------------------
    // Famille
    // ---------------------------------------------------------------------------------------

    /// « Aujourd'hui de {enfant} » : une ligne de tête par enfant, ses cours du jour avec les
    /// changements (annulé, remplacé, salle). Aucun motif de l'exception n'est transmis.
    async fn tuile_famille_edt(&self, e: Uuid, u: Uuid, r: &str, jour: NaiveDate) -> Source {
        let enfants = self.mes_enfants_for_parent(e, u, r).await?;
        let mut t = TuilePortail::nouvelle("edt.enfants", "Aujourd'hui", 8);
        if enfants.is_empty() {
            t.principal = Some("Aucun enfant n'est rattaché à votre compte".into());
            return Ok(Some(t));
        }
        let exceptions = self
            .edt_repo()
            .list_exceptions_jour(e, jour)
            .await
            .map_err(EntDbError::from)?;
        let plusieurs = enfants.len() > 1;
        for enf in &enfants {
            let creneaux = self
                .list_edt_eleve_jour_for_actor(e, r, u, enf.eleve.id, jour)
                .await?;
            let prenom = enf.eleve.prenom.clone();
            if creneaux.is_empty() {
                t.lignes.push(LignePortail {
                    libelle: if plusieurs {
                        format!("{prenom} · pas de cours aujourd'hui")
                    } else {
                        "Pas de cours aujourd'hui".into()
                    },
                    detail: None,
                    ton: TonLigne::Neutre,
                    lien: Some("/web/edt/semaine".into()),
                });
                continue;
            }
            for c in creneaux.iter().take(MAX_LIGNES) {
                let ex = exceptions.iter().find(|x| x.creneau_id == c.id);
                let (ton, mention) = match ex.map(|x| x.kind) {
                    Some(EdtExceptionKind::Annulation) => {
                        (TonLigne::Alerte, Some("annulé".to_string()))
                    }
                    Some(EdtExceptionKind::Remplacement) => {
                        (TonLigne::Attention, Some("remplacé".to_string()))
                    }
                    Some(EdtExceptionKind::ChangementSalle) => (
                        TonLigne::Attention,
                        Some(format!(
                            "salle {}",
                            ex.and_then(|x| x.nouvelle_salle.clone())
                                .unwrap_or_default()
                        )),
                    ),
                    _ => (TonLigne::Neutre, None),
                };
                let salle = c
                    .salle
                    .as_ref()
                    .filter(|s| !s.is_empty())
                    .map(|s| format!("salle {s}"));
                let detail = mention.or(salle);
                let libelle = if plusieurs {
                    format!(
                        "{} {} · {} ({prenom})",
                        hhmm(c.heure_debut),
                        c.matiere_libelle,
                        c.classe
                    )
                } else {
                    format!("{} {}", hhmm(c.heure_debut), c.matiere_libelle)
                };
                t.lignes.push(LignePortail {
                    libelle,
                    detail,
                    ton,
                    lien: Some("/web/edt/semaine".into()),
                });
            }
        }
        t.etat = EtatTuile::Ok;
        t.action = action("Emploi du temps", "/web/edt/semaine");
        Ok(Some(t))
    }

    /// « À faire » famille : **comptes** par type (justifier, signer), seulement pour les enfants
    /// où le lien le permet. Sans exercice de l'autorité parentale (`peut_justifier_absence`
    /// faux) : aucune tâche de décision, mention sobre (R-PO8).
    async fn tuile_famille_a_faire(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        // Source unique : l'index des tâches, revérifié à la lecture (R-PO3, R-PO4). Une famille ne
        // voit jamais une pastille concurrente de celle de l'à-faire ; les tâches pas encore visibles
        // (plage calme, R-PO31) ne sont pas comptées ; un responsable sans exercice de l'autorité
        // parentale ne reçoit aucune tâche de décision, seulement une mention sobre (R-PO8).
        let liste = self.a_faire_de(e, u, r, chrono::Utc::now()).await?;
        let mut t = TuilePortail::nouvelle("afaire.famille", "À faire", 4);
        let total = liste.compteur;
        t.nombre = Some(total);
        let mut par_nature: Vec<(&str, i64)> = Vec::new();
        for tache in liste.taches.iter().filter(|x| x.etat.est_ouvert()) {
            match par_nature.iter_mut().find(|(n, _)| *n == tache.nature) {
                Some((_, c)) => *c += 1,
                None => par_nature.push((tache.nature.as_str(), 1)),
            }
        }
        for (nature, n) in par_nature {
            let (un, plusieurs, lien) = match nature {
                "vs.justifier_absence" => (
                    "absence à justifier",
                    "absences à justifier",
                    "/web/a-faire",
                ),
                "vs.signer_carnet" => (
                    "mot du carnet à signer",
                    "mots du carnet à signer",
                    "/web/a-faire",
                ),
                "doc.signer" => ("document à signer", "documents à signer", "/web/a-faire"),
                _ => ("autre démarche", "autres démarches", "/web/a-faire"),
            };
            t.lignes.push(LignePortail {
                libelle: pluriel(n, un, plusieurs),
                detail: None,
                ton: TonLigne::Attention,
                lien: Some(lien.into()),
            });
        }
        if total > 0 {
            t.etat = EtatTuile::Ok;
            t.principal = Some(pluriel(total, "chose à faire", "choses à faire"));
            t.action = action("Voir et traiter", "/web/a-faire");
        } else if liste.mention.as_deref() == Some(MENTION_ABSENCES_EN_ATTENTE) {
            t.etat = EtatTuile::Ok;
            t.principal = Some("Des absences attendent un motif".into());
            t.action = action("Voir les absences", "/web/absences");
        } else {
            t.principal = Some("Rien à faire pour l'instant".into());
        }
        if let Some(m) = liste.mention.filter(|_| total == 0) {
            t.lignes.push(LignePortail::simple(&m));
        }
        Ok(Some(t))
    }

    /// Notes : **jamais affichées d'emblée** (DP-03, R-PO13) ; la tuile n'existe que si un lien
    /// permet de les voir, et n'embarque aucune note.
    async fn tuile_famille_notes(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let enfants = self.mes_enfants_for_parent(e, u, r).await?;
        if !enfants.iter().any(|x| x.peut_voir_notes) {
            return Ok(None);
        }
        let mut t = TuilePortail::nouvelle("notes.geste", "Dernières notes", 4);
        t.etat = EtatTuile::Ok;
        t.sur_geste = true;
        t.principal = Some("Les notes s'affichent à votre demande.".into());
        t.action = action("Afficher les notes", "/web/evaluations");
        Ok(Some(t))
    }

    // ---------------------------------------------------------------------------------------
    // Élève
    // ---------------------------------------------------------------------------------------

    async fn tuile_eleve_edt(&self, e: Uuid, u: Uuid, r: &str, jour: NaiveDate) -> Source {
        let creneaux = self.list_mes_creneaux(e, u, r, jour).await?;
        let mut t = TuilePortail::nouvelle("edt.journee", "Aujourd'hui", 8);
        if creneaux.is_empty() {
            t.principal = Some("Pas de cours aujourd'hui".into());
        } else {
            t.etat = EtatTuile::Ok;
            t.principal = Some(pluriel(
                creneaux.len() as i64,
                "cours aujourd'hui",
                "cours aujourd'hui",
            ));
            t.lignes = creneaux
                .iter()
                .take(8)
                .map(|c| LignePortail {
                    libelle: format!("{} {}", hhmm(c.heure_debut), c.matiere_libelle),
                    detail: c
                        .salle
                        .as_ref()
                        .filter(|s| !s.is_empty())
                        .map(|s| format!("salle {s}")),
                    ton: TonLigne::Neutre,
                    lien: Some("/web/emploi-du-temps".into()),
                })
                .collect();
        }
        t.action = action("Emploi du temps", "/web/emploi-du-temps");
        Ok(Some(t))
    }

    async fn tuile_eleve_notes(&self, e: Uuid, u: Uuid, _r: &str) -> Source {
        self.eleve_id_for_compte(e, u)
            .await?
            .ok_or(EntDbError::Forbidden)?;
        let mut t = TuilePortail::nouvelle("notes.geste", "Mes notes", 4);
        t.etat = EtatTuile::Ok;
        t.sur_geste = true;
        t.principal = Some("Tes notes s'affichent à ta demande.".into());
        t.action = action("Afficher mes notes", "/web/evaluations");
        Ok(Some(t))
    }

    // ---------------------------------------------------------------------------------------
    // Personnels
    // ---------------------------------------------------------------------------------------

    /// « Ma journée » du professeur : séances du jour avec l'état de l'appel (fait / à faire).
    async fn tuile_prof_journee(&self, e: Uuid, u: Uuid, r: &str, jour: NaiveDate) -> Source {
        if Role::parse(r) != Some(Role::Prof) {
            return Ok(None);
        }
        let creneaux = self.list_mes_creneaux(e, u, r, jour).await?;
        let etats = self.etat_appels_du_jour(e, jour).await?;
        let mut t = TuilePortail::nouvelle("edt.journee", "Ma journée", 8);
        if creneaux.is_empty() {
            t.principal = Some("Pas de cours aujourd'hui".into());
            t.action = action("Emploi du temps", "/web/emploi-du-temps");
            return Ok(Some(t));
        }
        let a_faire = creneaux
            .iter()
            .filter(|c| !etats.iter().any(|(id, s)| id == &c.id && s == "clos"))
            .count() as i64;
        t.etat = EtatTuile::Ok;
        t.nombre = Some(a_faire);
        t.principal = Some(if a_faire == 0 {
            "Tous vos appels sont faits".to_string()
        } else {
            pluriel(a_faire, "appel à faire", "appels à faire")
        });
        t.lignes = creneaux
            .iter()
            .map(|c| {
                let fait = etats.iter().any(|(id, s)| id == &c.id && s == "clos");
                LignePortail {
                    libelle: format!(
                        "{} {} · {}",
                        hhmm(c.heure_debut),
                        c.classe,
                        c.matiere_libelle
                    ),
                    detail: Some(format!(
                        "{}{}",
                        if fait { "appel fait" } else { "appel à faire" },
                        c.salle
                            .as_ref()
                            .filter(|s| !s.is_empty())
                            .map(|s| format!(" · salle {s}"))
                            .unwrap_or_default()
                    )),
                    ton: if fait {
                        TonLigne::Neutre
                    } else {
                        TonLigne::Attention
                    },
                    lien: Some(format!("/web/appel?jour={jour}&creneau={}", c.id)),
                }
            })
            .collect();
        t.action = action("Emploi du temps", "/web/emploi-du-temps");
        Ok(Some(t))
    }

    /// Séances **de la personne** dont l'appel du jour est fait.
    pub async fn mes_appels_faits(
        &self,
        e: Uuid,
        u: Uuid,
        r: &str,
        jour: NaiveDate,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let creneaux = self.list_mes_creneaux(e, u, r, jour).await?;
        let etats = self.etat_appels_du_jour(e, jour).await?;
        Ok(creneaux
            .iter()
            .filter(|c| etats.iter().any(|(id, s)| id == &c.id && s == "clos"))
            .map(|c| c.id)
            .collect())
    }

    /// Appels du jour de l'établissement : `(créneau, statut)`. Lecture sous `TenantTx` ; le
    /// professeur ne reçoit que l'état des créneaux de **sa** liste (filtré par l'appelant).
    async fn etat_appels_du_jour(
        &self,
        e: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        let mut tx = crate::TenantTx::begin(self.pool(), e).await?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT creneau_id, statut FROM ent_appel
              WHERE etablissement_id = $1 AND jour = $2 AND creneau_id IS NOT NULL",
        )
        .bind(e)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(crate::vie_scolaire::db)?;
        Ok(l)
    }

    /// Vie scolaire : absents du jour, justificatifs à trancher, retards, appels non faits.
    /// Compteurs et séances (classe, matière, heure) : aucun nom d'élève sur l'accueil.
    async fn tuile_vs_jour(&self, e: Uuid, u: Uuid, r: &str, maintenant: NaiveDateTime) -> Source {
        let tj = self
            .tableau_du_jour_for_actor(e, u, r, maintenant.date(), maintenant)
            .await?;
        let mut t = TuilePortail::nouvelle("vs.jour", "Vie scolaire du jour", 8);
        let sans_appel = tj.verification.seances_sans_appel.len() as i64;
        let absents = tj.absents.len() as i64;
        t.etat = EtatTuile::Ok;
        t.nombre = Some(sans_appel + tj.a_traiter);
        t.principal = Some(format!(
            "{} aujourd'hui",
            pluriel(absents, "élève absent", "élèves absents")
        ));
        t.lignes.push(LignePortail {
            libelle: pluriel(
                tj.a_traiter,
                "absence du jour à traiter",
                "absences du jour à traiter",
            ),
            detail: None,
            ton: if tj.a_traiter > 0 {
                TonLigne::Attention
            } else {
                TonLigne::Neutre
            },
            lien: Some("/web/journee".into()),
        });
        t.lignes.push(LignePortail {
            libelle: pluriel(tj.retards.len() as i64, "retard", "retards"),
            detail: None,
            ton: TonLigne::Neutre,
            lien: Some("/web/journee".into()),
        });
        t.lignes.push(LignePortail {
            libelle: if sans_appel == 0 {
                "Tous les appels sont faits".into()
            } else {
                pluriel(sans_appel, "appel non fait", "appels non faits")
            },
            detail: None,
            ton: if sans_appel > 0 {
                TonLigne::Alerte
            } else {
                TonLigne::Neutre
            },
            lien: Some("/web/journee".into()),
        });
        for s in tj.verification.seances_sans_appel.iter().take(MAX_LIGNES) {
            t.lignes.push(LignePortail {
                libelle: format!("{} {} · {}", hhmm(s.heure_debut), s.classe, s.matiere),
                detail: Some(if s.etat == "non_clos" {
                    "appel non clos".into()
                } else {
                    "appel non fait".into()
                }),
                ton: TonLigne::Alerte,
                lien: Some("/web/journee".into()),
            });
        }
        t.action = action("Ouvrir la vie scolaire", "/web/journee");
        Ok(Some(t))
    }

    /// Accueil : « Déclarer une absence » (appel d'un parent). Conditionné par le droit D-017.
    async fn tuile_accueil(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        if !self
            .a_action_etablissement(e, u, r, Action::AbsencesDeclarer)
            .await?
        {
            return Ok(None);
        }
        let mut t = TuilePortail::nouvelle("accueil.absence", "Accueil", 4);
        t.etat = EtatTuile::Ok;
        t.principal = Some("Un parent appelle pour une absence ?".into());
        t.action = action("Déclarer une absence", "/web/journee");
        Ok(Some(t))
    }

    /// Secrétariat : dossiers d'inscription à instruire (déposés, en instruction, incomplets).
    async fn tuile_inscriptions(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        if Role::parse(r).is_some_and(|b| matches!(b, Role::Parent | Role::Eleve)) {
            return Ok(None);
        }
        let dossiers = self.list_dossiers_for_actor(e, u, r, None, None).await?;
        let n = dossiers
            .iter()
            .filter(|d| {
                matches!(
                    d.statut.as_str(),
                    "deposee" | "en_instruction" | "incomplet"
                )
            })
            .count() as i64;
        Ok(Some(tuile_compteur(
            "inscriptions.instruire",
            "Inscriptions à instruire",
            4,
            n,
            ("dossier à instruire", "dossiers à instruire"),
            "Aucun dossier en attente",
            action("Ouvrir les inscriptions", "/web/inscriptions"),
        )))
    }

    /// Secrétariat : propositions de changement de coordonnées en attente de décision.
    async fn tuile_propositions(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let l = self
            .propositions_pour_acteur(r, e, u, crate::propositions::FiltrePropositions::default())
            .await?;
        Ok(Some(tuile_compteur(
            "eleves.propositions",
            "Coordonnées à valider",
            4,
            l.len() as i64,
            ("proposition à traiter", "propositions à traiter"),
            "Aucune proposition en attente",
            action("Voir les propositions", "/web/fiches/propositions"),
        )))
    }

    /// Direction : protections à confirmer (adresses parquées, « ne pas solliciter »). Comptes
    /// seulement : l'identité des personnes protégées n'est jamais sur l'accueil.
    async fn tuile_protections(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let a = self.alertes_protection_for_actor(e, u, r).await?;
        let n = (a.adresses_a_traiter.len() + a.ne_pas_solliciter_a_confirmer.len()) as i64;
        let mut t = tuile_compteur(
            "direction.protections",
            "Protections à confirmer",
            4,
            n,
            ("protection à confirmer", "protections à confirmer"),
            "Aucune protection à confirmer",
            action("Examiner", "/web/direction/protections"),
        );
        if n > 0 {
            t.lignes.push(LignePortail {
                libelle: "Ne peut pas attendre".into(),
                detail: None,
                ton: TonLigne::Alerte,
                lien: Some("/web/direction/protections".into()),
            });
        }
        Ok(Some(t))
    }

    /// Direction : personnels absents aujourd'hui (compte et noms de service ; **jamais le motif**).
    /// Réservé à la direction : la lecture brute du service est ouverte à tout le personnel.
    async fn tuile_absences_personnels(
        &self,
        e: Uuid,
        _r: &str,
        jour: NaiveDate,
        base: Role,
    ) -> Source {
        if !matches!(base, Role::Direction | Role::Admin) {
            return Ok(None);
        }
        // Compte seulement (jamais la nature ni un nom) : lecture interne, le profil est contrôlé ci-dessus.
        let n = self.nombre_absents_rh_le(e, jour).await?;
        Ok(Some(tuile_compteur(
            "personnels.absences",
            "Personnels absents",
            4,
            n,
            (
                "personnel absent aujourd'hui",
                "personnels absents aujourd'hui",
            ),
            "Aucun personnel absent",
            None,
        )))
    }
}
