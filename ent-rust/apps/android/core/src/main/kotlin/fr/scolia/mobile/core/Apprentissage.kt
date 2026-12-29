package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Apprentissage (socle 51, lots PBA9 et PBA10), lecture seule ----------
// Sources : `ent-api/src/apprentissage_suivi.rs` (routes `/apprentissage/*`). L'apprenti voit son contrat, ses visites, ses
// entretiens et son livret ; le formateur ou le coordinateur (droit `apprentissage.livret`) voit les contrats suivis et les
// alertes de rupture. Le serveur juge tout ; saisies, signatures, dérogations et échanges avec le CFA restent sur le web (D-003).

/** Une visite en entreprise vue par l'apprenti : jamais le compte rendu du formateur. */
@Serializable
data class VisiteApprenti(
    val id: String,
    @SerialName("prevue_le") val prevueLe: String,
    val lieu: String? = null,
    /** `planifiee`, `confirmee`, `realisee` ou `annulee`. */
    val etat: String,
)

/** Un entretien tripartite : brouillon tant que les trois signatures ne sont pas là. */
@Serializable
data class EntretienApprenti(
    val id: String,
    @SerialName("tenu_le") val tenuLe: String,
    @SerialName("compte_rendu") val compteRendu: String,
    /** `brouillon` ou `signe`. */
    val etat: String,
    @SerialName("signe_par_moi") val signeParMoi: Boolean = false,
)

/** `GET /apprentissage/mes-contrats` : un contrat de l'apprenti avec son suivi. */
@Serializable
data class MonContrat(
    val id: String,
    @SerialName("diplome_code") val diplomeCode: String,
    val debut: String,
    val fin: String,
    val etat: String,
    val visites: List<VisiteApprenti> = emptyList(),
    val entretiens: List<EntretienApprenti> = emptyList(),
)

/** Une ligne du livret d'apprentissage (version courante). */
@Serializable
data class LigneLivretMobile(
    val id: String,
    @SerialName("element_code") val elementCode: String,
    @SerialName("element_libelle") val elementLibelle: String,
    @SerialName("observe_le") val observeLe: String,
    /** `formateur` ou `apprenti`. */
    val role: String,
    val appreciation: String,
    val niveau: Int? = null,
)

/** `GET /apprentissage/mon-calendrier` : un jour du calendrier d'alternance de l'apprenti (exceptions individuelles comprises). */
@Serializable
data class JourAlternance(
    val jour: String,
    /** `centre`, `entreprise` ou `conge`. */
    val lieu: String,
)

/** `GET /postbac/mon-statut` : une période du statut d'apprenant de l'apprenti (`au` absent tant qu'elle est ouverte). */
@Serializable
data class PeriodeStatutMobile(
    val id: String,
    val statut: String,
    val du: String,
    val au: String? = null,
)

/** `GET /apprentissage/contrats` : un contrat suivi par le formateur. */
@Serializable
data class ContratSuiviMobile(
    val id: String,
    val nom: String,
    val prenom: String,
    @SerialName("diplome_code") val diplomeCode: String,
    val debut: String,
    val fin: String,
    val etat: String,
)

/** `GET /apprentissage/alertes` : une alerte ouverte. */
@Serializable
data class AlerteMobile(
    val id: String,
    @SerialName("contrat_id") val contratId: String,
    val nature: String,
    val description: String,
)

/** Une demi-journée d'absence transmise à l'employeur : jamais de motif. */
@Serializable
data class LigneRecapMobile(
    val jour: String,
    /** `matin` ou `apres_midi`. */
    val periode: String,
    @SerialName("minutes_manquees") val minutesManquees: Int,
    val justifiee: Boolean,
)

/** `GET /apprentissage/mes-recaps` : ce qui part (ou est parti) à l'employeur pour une semaine. */
@Serializable
data class RecapEmployeurMobile(
    val id: String,
    val du: String,
    val au: String,
    @SerialName("valide_le") val valideLe: String? = null,
    val signalement: String? = null,
    val lignes: List<LigneRecapMobile> = emptyList(),
)

/** Libellés et règles d'affichage (identiques au web, `ent-web-app/src/modules/apprentissage_suivi.rs`). */
object Apprentissage {
    val MODULE = Module("APPRENTISSAGE", "Apprentissage", 192, "liste")

    /** Visible de l'apprenti (profil élève) et du personnel qui suit les apprentis ; le serveur reste seul juge. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.ELEVE || (c.profil == Profil.PERSONNEL && c.aEtablissement("apprentissage.livret"))
    }

    fun libelleEtatContrat(etat: String) = when (etat) {
        "projet" -> "En préparation"
        "signe" -> "Signé"
        "depose" -> "Déposé"
        "en_cours" -> "En cours"
        "suspendu" -> "Suspendu"
        "rompu" -> "Rompu"
        "termine" -> "Terminé"
        else -> etat
    }

    fun libelleEtatVisite(etat: String) = when (etat) {
        "planifiee" -> "Planifiée"
        "confirmee" -> "Confirmée par le maître d'apprentissage"
        "realisee" -> "Réalisée"
        "annulee" -> "Annulée"
        else -> etat
    }

    fun libelleEntretien(e: EntretienApprenti) = when {
        e.etat == "signe" -> "Signé par les trois parties"
        e.signeParMoi -> "Vous avez signé ; en attente des autres parties"
        else -> "À signer sur le web"
    }

    fun libelleNature(nature: String) = when (nature) {
        "risque_rupture" -> "Risque de rupture"
        "difficulte" -> "Difficulté"
        else -> "Autre"
    }

    fun libelleLieu(lieu: String) = when (lieu) {
        "centre" -> "Au centre de formation"
        "entreprise" -> "En entreprise"
        "conge" -> "Congé"
        else -> lieu
    }

    fun libelleStatut(statut: String) = when (statut) {
        "scolaire" -> "Élève"
        "etudiant" -> "Étudiant"
        "apprenti" -> "Apprenti"
        "apprenti_sans_contrat" -> "Apprenti sans contrat"
        "stagiaire_formation_continue" -> "Stagiaire de la formation continue"
        else -> "Autre"
    }

    fun libellePeriode(du: String, au: String?) = if (au == null) "depuis le $du" else "du $du au $au (exclu)"

    fun libelleDemiJournee(periode: String) = if (periode == "matin") "matin" else "après-midi"

    fun libelleRecap(r: RecapEmployeurMobile) = when {
        r.valideLe != null -> "Envoyé à votre employeur"
        r.signalement != null -> "Erreur signalée, en cours de vérification"
        else -> "Pas encore envoyé"
    }

    fun libelleRole(role: String) = if (role == "apprenti") "Vous" else "Formateur"

    fun niveau(n: Int?): String = n?.let { "niveau $it sur 4" } ?: "sans niveau"
}

// ---------- Appels (lecture seule) ----------

suspend fun ApiClient.mesContratsApprentissage(): List<MonContrat> =
    get("/apprentissage/mes-contrats", ListSerializer(MonContrat.serializer()))

suspend fun ApiClient.mesRecapsEmployeur(): List<RecapEmployeurMobile> =
    get("/apprentissage/mes-recaps", ListSerializer(RecapEmployeurMobile.serializer()))

suspend fun ApiClient.signalerRecapEmployeur(recap: String, texte: String) =
    postSansReponse("/apprentissage/mes-recaps/${ApiClient.q(recap)}/signaler", buildJsonObject { put("texte", texte) }.toString())

suspend fun ApiClient.monLivret(contrat: String): List<LigneLivretMobile> =
    get("/apprentissage/mon-livret/${ApiClient.q(contrat)}", ListSerializer(LigneLivretMobile.serializer()))

suspend fun ApiClient.contratsSuivis(): List<ContratSuiviMobile> =
    get("/apprentissage/contrats", ListSerializer(ContratSuiviMobile.serializer()))

suspend fun ApiClient.alertesApprentissage(): List<AlerteMobile> =
    get("/apprentissage/alertes", ListSerializer(AlerteMobile.serializer()))

suspend fun ApiClient.monCalendrierAlternance(du: String, au: String): List<JourAlternance> =
    get("/apprentissage/mon-calendrier?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(JourAlternance.serializer()))

suspend fun ApiClient.monStatutApprenant(): List<PeriodeStatutMobile> =
    get("/postbac/mon-statut", ListSerializer(PeriodeStatutMobile.serializer()))
