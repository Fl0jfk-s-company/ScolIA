//! Comptes payeurs (socle 24, lots F1 et F2) : routes `/finances/guichet/*`, `/finances/comptes`,
//! `/finances/eleves/{id}/payeurs|designations` et `/finances/consequences*` d'`ent-api`, inchangées. Les types de
//! réponse sont ceux d'`ent-types` (partagés avec le serveur). Montants en centimes, parts en points de base
//! (10 000 = 100 %) : jamais de flottant. Qui voit quoi (guichet, comptes, conséquences) et la règle des parts
//! sont décidés par le serveur ; ce client ne fait que relayer.

use chrono::NaiveDate;
use ent_types::finances::{AlternanceConsoBody, AlternanceConsoDto};
use ent_types::finances_comptes::{
    AccuseDemandeDto, CompteDto, CompteEnfantDto, CompteIncompletDto, ConsequenceDto,
    DesignationAAccepterDto, DesignationEnAttenteDto, DesignationMandatBody, GuichetCompteDto,
    GuichetPayeurDto, JournalLigneDto, MonCompteDto, PayeursDto, PriseEnChargeDto,
    RapportAlertesDto, RapportRepriseDto, RegleFratrieDto, ResultatConsequencesDto,
    ResultatDesignationDto, TacheDto, TrancheImposeeBody,
};
use serde::Serialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Une part d'une répartition : compte payeur, part en points de base, rang (1 principal, 2 suivant).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SaisiePart {
    pub compte_id: Uuid,
    pub part_bps: i32,
    pub rang: i16,
}

/// Pièce de répartition : jugement, convention homologuée ou accord des deux.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SaisiePiece {
    pub nature: String,
    pub reference: String,
    pub document_id: Option<Uuid>,
}

/// Corps de `POST /finances/eleves/{id}/designations`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SaisieDesignation {
    pub categorie: String,
    pub parts: Vec<SaisiePart>,
    pub date_effet: NaiveDate,
    pub piece: Option<SaisiePiece>,
    pub motif: Option<String>,
}

/// Corps de `POST /finances/eleves/{id}/payeur-majeur` : catégories vides = tout passe à l'élève.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SaisiePayeurMajeur {
    pub date_effet: NaiveDate,
    pub categories: Vec<String>,
    pub motif: Option<String>,
}

/// Corps de `POST /finances/comptes` : un organisme payeur (employeur, comité d'entreprise, aide sociale, mairie).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SaisieOrganisme {
    pub libelle: String,
    pub siret: Option<String>,
    pub reference_client: Option<String>,
    pub organisme_public: bool,
    pub chorus_pro: bool,
}

/// Corps de `POST /finances/prises-en-charge` : plafond en centimes, absent = sans plafond.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SaisiePriseEnCharge {
    pub compte_id: Uuid,
    pub eleve_id: Uuid,
    pub reference: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub categories: Vec<String>,
    pub plafond_centimes: Option<i64>,
}

/// Corps de `POST /finances/famille/demande-repartition` : un parent seul demande au secrétariat de répartir la facture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SaisieDemandeRepartition {
    pub eleve_id: Uuid,
    pub categorie: String,
    pub commentaire: Option<String>,
}

impl ApiClient {
    /// `POST /finances/comptes/reprise` : crée les comptes payeurs des foyers existants (reprise, sans doublon).
    pub async fn finances_reprendre_comptes(&self) -> Result<RapportRepriseDto, ApiError> {
        self.appel(Methode::Post, "/finances/comptes/reprise", None)
            .await
    }

    /// `GET /finances/mes-comptes` : les comptes payeurs de la personne connectée.
    pub async fn finances_mes_comptes(&self) -> Result<Vec<MonCompteDto>, ApiError> {
        self.appel(Methode::Get, "/finances/mes-comptes", None)
            .await
    }

    /// `POST /finances/famille/demande-repartition` : crée une tâche pour le secrétariat, ne change rien.
    pub async fn finances_demander_repartition(
        &self,
        saisie: &SaisieDemandeRepartition,
    ) -> Result<AccuseDemandeDto, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            "/finances/famille/demande-repartition",
            Some(corps),
        )
        .await
    }

    /// `GET /finances/guichet/recherche` : nom et prénom complets du payeur présent (5 résultats au plus, sans
    /// adresse ni solde). Soumise au quota du guichet et journalisée. `auth` : `presentiel`, `espace_connecte` ou
    /// `rappel_numero_enregistre`.
    pub async fn guichet_rechercher(
        &self,
        nom: &str,
        prenom: &str,
        auth: &str,
    ) -> Result<Vec<GuichetPayeurDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/finances/guichet/recherche?nom={}&prenom={}&auth={auth}",
                crate::communication::encoder_requete(nom),
                crate::communication::encoder_requete(prenom)
            ),
            None,
        )
        .await
    }

    /// `GET /finances/guichet/comptes/{id}` : solde, échéances et (selon le rôle) documents du seul payeur présent.
    pub async fn guichet_compte(
        &self,
        compte: Uuid,
        auth: &str,
        motif: &str,
    ) -> Result<GuichetCompteDto, ApiError> {
        let chemin = format!("/finances/guichet/comptes/{compte}");
        match motif.trim() {
            "" => {
                self.appel(Methode::Get, &format!("{chemin}?auth={auth}"), None)
                    .await
            }
            m => {
                let corps = serde_json::json!({ "auth": auth, "motif": m });
                self.appel(Methode::Post, &chemin, Some(corps)).await
            }
        }
    }

    /// `GET /finances/comptes-proteges` : comptes désignés et protection d'office des familles du personnel.
    pub async fn finances_protections(
        &self,
    ) -> Result<ent_types::finances::ProtectionsDto, ApiError> {
        self.appel(Methode::Get, "/finances/comptes-proteges", None)
            .await
    }

    pub async fn finances_regler_protection(
        &self,
        b: &ent_types::finances::ProtectionCompteBody,
    ) -> Result<ent_types::finances::ProtectionsDto, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/finances/comptes-proteges", Some(corps))
            .await
    }

    /// `GET /finances/comptes?pour_choix=true` : tous les comptes débiteurs, pour choisir un foyer (`facturation.lire`).
    pub async fn finances_comptes(&self) -> Result<Vec<CompteDto>, ApiError> {
        self.appel(Methode::Get, "/finances/comptes?pour_choix=true", None)
            .await
    }

    /// `GET /finances/eleves/{id}/comptes-payeurs` : les comptes qui paient pour l'enfant et ce qui leur manque.
    pub async fn finances_alternance(&self, eleve: Uuid) -> Result<AlternanceConsoDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/eleves/{eleve}/alternance"),
            None,
        )
        .await
    }

    pub async fn finances_regler_alternance(
        &self,
        eleve: Uuid,
        actif: bool,
    ) -> Result<AlternanceConsoDto, ApiError> {
        let corps = serde_json::to_value(AlternanceConsoBody { actif })
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/finances/eleves/{eleve}/alternance"),
            Some(corps),
        )
        .await
    }

    pub async fn finances_comptes_de_l_eleve(
        &self,
        eleve: Uuid,
        annee: &str,
    ) -> Result<Vec<CompteEnfantDto>, ApiError> {
        let chemin = format!(
            "/finances/eleves/{eleve}/comptes-payeurs?annee_scolaire={}",
            crate::communication::encoder_requete(annee)
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /finances/comptes-incomplets` : ce qui manque avant l'émission.
    pub async fn finances_comptes_incomplets(
        &self,
        annee: &str,
    ) -> Result<Vec<CompteIncompletDto>, ApiError> {
        let chemin = format!(
            "/finances/comptes-incomplets?annee_scolaire={}",
            crate::communication::encoder_requete(annee)
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `PUT /finances/comptes-debiteurs/{id}/tranche` : quotient retenu par l'établissement.
    pub async fn finances_imposer_tranche(
        &self,
        foyer: Uuid,
        corps: &TrancheImposeeBody,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                &format!("/finances/comptes-debiteurs/{foyer}/tranche"),
                Some(serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?),
            )
            .await?;
        Ok(())
    }

    /// `DELETE /finances/comptes-debiteurs/{id}/tranche`.
    pub async fn finances_retirer_tranche(&self, foyer: Uuid, annee: &str) -> Result<(), ApiError> {
        let chemin = format!(
            "/finances/comptes-debiteurs/{foyer}/tranche?annee_scolaire={}",
            crate::communication::encoder_requete(annee)
        );
        let _: serde_json::Value = self.appel(Methode::Delete, &chemin, None).await?;
        Ok(())
    }

    /// `PUT /foyers/{id}/quotient` : quotient familial saisi pour l'année.
    pub async fn finances_saisir_quotient(
        &self,
        foyer: Uuid,
        annee: &str,
        quotient_centimes: i64,
        parts_x100: i32,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                &format!("/foyers/{foyer}/quotient"),
                Some(serde_json::json!({
                    "foyer_id": foyer,
                    "annee_scolaire": annee,
                    "quotient_centimes": quotient_centimes,
                    "parts_x100": parts_x100,
                })),
            )
            .await?;
        Ok(())
    }

    /// `PUT /finances/comptes-debiteurs/{id}/mandat` : le mandat à prélever.
    pub async fn finances_designer_mandat(
        &self,
        foyer: Uuid,
        mandat_id: Uuid,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(DesignationMandatBody { mandat_id })
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                &format!("/finances/comptes-debiteurs/{foyer}/mandat"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    /// `GET /finances/regle-fratrie`.
    pub async fn finances_regle_fratrie(&self) -> Result<RegleFratrieDto, ApiError> {
        self.appel(Methode::Get, "/finances/regle-fratrie", None)
            .await
    }

    /// `PUT /finances/regle-fratrie`.
    pub async fn finances_regler_fratrie(&self, regle: RegleFratrieDto) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                "/finances/regle-fratrie",
                Some(serde_json::json!(regle)),
            )
            .await?;
        Ok(())
    }

    /// `GET /finances/eleves/{id}/payeurs?categorie=&date=` : la répartition en vigueur à une date.
    pub async fn finances_payeurs(
        &self,
        eleve: Uuid,
        categorie: &str,
        date: Option<NaiveDate>,
    ) -> Result<PayeursDto, ApiError> {
        let mut chemin = format!("/finances/eleves/{eleve}/payeurs?categorie={categorie}");
        if let Some(d) = date {
            chemin.push_str(&format!("&date={d}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /finances/eleves/{id}/designations` : propose une répartition. Effective tout de suite avec une pièce,
    /// sinon en attente de l'acceptation des payeurs désignés.
    pub async fn finances_designer_payeurs(
        &self,
        eleve: Uuid,
        saisie: &SaisieDesignation,
    ) -> Result<ResultatDesignationDto, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/finances/eleves/{eleve}/designations"),
            Some(corps),
        )
        .await
    }

    /// `GET /finances/eleves/{id}/designations` : les répartitions qui ne sont pas encore en vigueur.
    pub async fn finances_designations_en_attente(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<DesignationEnAttenteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/eleves/{eleve}/designations"),
            None,
        )
        .await
    }

    /// `POST /finances/designations/{groupe}/piece` : la pièce de répartition met la proposition en vigueur.
    pub async fn finances_joindre_piece_designation(
        &self,
        groupe: Uuid,
        piece: &SaisiePiece,
    ) -> Result<ResultatDesignationDto, ApiError> {
        let corps = serde_json::json!({ "piece": piece });
        self.appel(
            Methode::Post,
            &format!("/finances/designations/{groupe}/piece"),
            Some(corps),
        )
        .await
    }

    /// `POST /finances/eleves/{id}/payeur-majeur` : le paiement passe à l'élève majeur, après son acceptation.
    pub async fn finances_transferer_payeur_majeur(
        &self,
        eleve: Uuid,
        saisie: &SaisiePayeurMajeur,
    ) -> Result<ResultatDesignationDto, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/finances/eleves/{eleve}/payeur-majeur"),
            Some(corps),
        )
        .await
    }

    /// `GET /finances/consequences?eleve_id=` : conséquences proposées sur les pièces déjà émises.
    pub async fn finances_consequences(
        &self,
        eleve: Option<Uuid>,
    ) -> Result<Vec<ConsequenceDto>, ApiError> {
        let chemin = match eleve {
            Some(e) => format!("/finances/consequences?eleve_id={e}"),
            None => "/finances/consequences".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /finances/consequences/{groupe}/decision` : applique (brouillons d'avoir à émettre ensuite) ou refuse
    /// (motif obligatoire).
    pub async fn finances_decider_consequences(
        &self,
        groupe: Uuid,
        appliquer: bool,
        motif: Option<&str>,
    ) -> Result<ResultatConsequencesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/consequences/{groupe}/decision"),
            Some(serde_json::json!({ "appliquer": appliquer, "motif": motif })),
        )
        .await
    }

    /// `GET /finances/comptes?a_verifier=&type_debiteur=` : filtres facultatifs.
    pub async fn finances_comptes_filtres(
        &self,
        a_verifier: bool,
        type_debiteur: &str,
    ) -> Result<Vec<CompteDto>, ApiError> {
        let mut q: Vec<String> = Vec::new();
        if a_verifier {
            q.push("a_verifier=true".into());
        }
        if !type_debiteur.is_empty() {
            q.push(format!("type_debiteur={type_debiteur}"));
        }
        let chemin = if q.is_empty() {
            "/finances/comptes".to_string()
        } else {
            format!("/finances/comptes?{}", q.join("&"))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /finances/comptes` : crée un compte d'organisme (SIRET contrôlé par le serveur).
    pub async fn finances_creer_organisme(
        &self,
        saisie: &SaisieOrganisme,
    ) -> Result<CompteDto, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/finances/comptes", Some(corps))
            .await
    }

    /// `GET /finances/prises-en-charge` : 500 au plus ; la référence est masquée pour qui n'a pas `facturation.lire`.
    pub async fn finances_prises_en_charge(&self) -> Result<Vec<PriseEnChargeDto>, ApiError> {
        self.appel(Methode::Get, "/finances/prises-en-charge", None)
            .await
    }

    /// `POST /finances/prises-en-charge`.
    pub async fn finances_creer_prise_en_charge(
        &self,
        saisie: &SaisiePriseEnCharge,
    ) -> Result<PriseEnChargeDto, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/finances/prises-en-charge", Some(corps))
            .await
    }

    /// `POST /finances/prises-en-charge/{id}/reactiver` : nouvelle fin et motif (3 à 200 caractères), journalisés.
    pub async fn finances_reactiver_prise(
        &self,
        id: Uuid,
        au: NaiveDate,
        motif: &str,
    ) -> Result<PriseEnChargeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/prises-en-charge/{id}/reactiver"),
            Some(serde_json::json!({ "au": au, "motif": motif })),
        )
        .await
    }

    /// `POST /finances/prises-en-charge/alertes` : le jour de référence est celui du serveur.
    pub async fn finances_alerter_prises(&self) -> Result<RapportAlertesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/prises-en-charge/alertes",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /finances/taches?statut=` : `ouverte` (défaut), `resolue` ou `abandonnee`.
    pub async fn finances_taches(&self, statut: &str) -> Result<Vec<TacheDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/taches?statut={statut}"),
            None,
        )
        .await
    }

    /// `POST /finances/taches/{id}/abandonner` : motif obligatoire (300 caractères au plus).
    pub async fn finances_abandonner_tache(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/taches/{id}/abandonner"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /finances/famille/designations-a-accepter` : les répartitions proposées qui attendent la réponse de la
    /// personne connectée (ses parts et le nombre des autres payeurs, jamais leur identité).
    pub async fn finances_designations_a_accepter(
        &self,
    ) -> Result<Vec<DesignationAAccepterDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/finances/famille/designations-a-accepter",
            None,
        )
        .await
    }

    /// `POST /finances/designations/{groupe}/accepter|refuser` : un refus ne change rien et prévient le secrétariat.
    pub async fn finances_repondre_designation(
        &self,
        groupe: Uuid,
        accepter: bool,
    ) -> Result<ResultatDesignationDto, ApiError> {
        let action = if accepter { "accepter" } else { "refuser" };
        self.appel(
            Methode::Post,
            &format!("/finances/designations/{groupe}/{action}"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /finances/journal?limite=` : le journal financier (ajout seul). `facturation.journal` voit tout ; un autre
    /// membre de la facturation ne voit que ses propres gestes. 500 lignes au plus.
    pub async fn finances_journal(
        &self,
        limite: u32,
        iban: bool,
    ) -> Result<Vec<JournalLigneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/journal?limite={limite}&iban={iban}"),
            None,
        )
        .await
    }

    /// `POST /finances/guichet/quota` : nombre d'actions par agent et par jour au guichet (1 à 1 000) ; renvoie la valeur
    /// enregistrée.
    pub async fn finances_definir_quota_guichet(&self, par_jour: i32) -> Result<i32, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/guichet/quota",
            Some(serde_json::json!({ "par_jour": par_jour })),
        )
        .await
    }
}
