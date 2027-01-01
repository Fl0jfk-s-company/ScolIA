package fr.scolia.mobile.core

import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Autorisation de voyage » (socle voyages, famille et élève majeur) : accepter ou refuser l'engagement d'une sortie ou d'un voyage, pour
// son enfant (titulaire) ou pour soi-même (élève majeur : lui seul signe). Sources : `ent-db/src/voyages_engagement.rs`
// (`EngagementFamille`), `ent-api/src/voyages_engagement.rs` ; routes `GET /voyages-engagements`,
// `POST /voyages/{id}/engagement/{participant}/signer` (corps `{decision, prix_centimes}` : le prix **affiché** est renvoyé pour accepter
// une sortie à prix annoncé, sinon le serveur refuse), `POST /voyages/{id}/engagement/{participant}/opposition` (titulaire seulement).
// Le serveur juge tout (lien, majorité, sortie ouverte, `signable`, prix à jour). Jamais gardé hors ligne. Les paiements et les pièces
// restent sur le web.

@Serializable
data class EngagementVoyage(
    @SerialName("sortie_id") val sortieId: String,
    @SerialName("participant_id") val participantId: String,
    val titre: String,
    val debut: String,
    val fin: String,
    @SerialName("point_rendez_vous") val pointRendezVous: String? = null,
    @SerialName("enfant_prenom") val enfantPrenom: String,
    /** `accepte`, `refuse` ou absent tant que rien n'est signé. */
    val decision: String? = null,
    val signable: Boolean = false,
    @SerialName("destination_libelle") val destinationLibelle: String? = null,
    @SerialName("paiement_modalites") val paiementModalites: String? = null,
    /** Dernier prix annoncé aux familles, en centimes, par élève ; absent tant qu'aucun prix n'est figé. */
    @SerialName("prix_centimes") val prixCentimes: Long? = null,
    /** Inscriptions closes : plus d'acceptation depuis l'appli (le refus reste possible). */
    @SerialName("inscriptions_closes") val inscriptionsCloses: Boolean = false,
)

@Serializable
data class DecisionEngagement(
    val decision: String,
    /** Le prix vu par la personne : exigé pour accepter une sortie à prix annoncé (le serveur refuse si le prix a changé). */
    @SerialName("prix_centimes") val prixCentimes: Long? = null,
)

@Serializable
data class EtatEngagementVoyage(val etat: String)

object EngagementVoyageEcran {
    val MODULE = Module("ENGAGEMENT_VOYAGE", "Autorisation de voyage", 172, "valide")

    /** Les familles et les élèves ; le serveur ne renvoie que les enfants dont la personne est titulaire, ou l'élève majeur lui-même. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE || c.profil == Profil.ELEVE }

    const val ACCEPTE = "Autorisation donnée."
    const val REFUSE = "Participation refusée."
    const val AUCUN = "Aucune autorisation de voyage à donner."
    const val OPPOSITION = "Votre opposition est transmise à la direction."
    const val MENTION_OPPOSITION = "Votre opposition bloque l'inscription jusqu'à la décision de la direction. L'autre responsable n'est pas prévenu de votre position."
    const val MENTION_WEB = "Les paiements et les pièces du voyage se règlent sur le web."

    fun libelleDecision(d: String?): String = when (d) {
        "accepte" -> "Autorisation donnée"
        "refuse" -> "Participation refusée"
        else -> "En attente de votre réponse"
    }

    private val JOUR: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy")

    /** « 12/10/2026 », jour de Paris de l'instant UTC envoyé par le serveur ; un format inattendu est rendu tel quel. */
    fun dateFr(iso: String): String = runCatching { JOUR.format(Instant.parse(iso).atZone(ZoneId.of("Europe/Paris"))) }.getOrDefault(iso)

    fun periode(e: EngagementVoyage): String {
        val d = dateFr(e.debut)
        val f = dateFr(e.fin)
        return if (d == f) "le $d" else "du $d au $f"
    }

    fun titre(e: EngagementVoyage): String = "${e.titre} · ${e.enfantPrenom}"

    /** À signer d'abord, puis par date de début ; ordre stable. */
    fun trier(l: List<EngagementVoyage>): List<EngagementVoyage> =
        l.sortedWith(compareBy<EngagementVoyage> { !it.signable }.thenBy { it.debut }.thenBy { it.enfantPrenom }.thenBy { it.participantId })

    /** `45000` devient « Participation : 450,00 € par élève » ; rien tant qu'aucun prix n'est annoncé. */
    fun libellePrix(e: EngagementVoyage): String? = e.prixCentimes?.let { "Participation : ${Voyages.euros(it)} par élève" }

    fun libellePaiement(e: EngagementVoyage): String? = e.paiementModalites?.takeIf { it.isNotBlank() }?.let { "Paiement : $it" }

    /** Phrase du dialogue de confirmation : ce que la personne accepte, prix compris. */
    fun resumeConfirmation(e: EngagementVoyage): String =
        listOfNotNull("${titre(e)}, ${periode(e)}.", libellePrix(e)).joinToString(" ")

    /** Seul un titulaire s'oppose (l'élève majeur signe ou refuse lui-même, sans autre responsable à départager). */
    fun peutOpposer(profil: Profil, e: EngagementVoyage): Boolean = profil == Profil.FAMILLE && e.signable

    fun phrase(decision: String): String = if (decision == "accepte") ACCEPTE else REFUSE

    /** Le prix accepté fait partie de l'intention : un accord au nouveau prix n'est jamais le renvoi de l'ancien. */
    fun intention(e: EngagementVoyage, decision: String): String =
        famille(e) + decision + (if (decision == "accepte") e.prixCentimes?.let { ":$it" }.orEmpty() else "")

    fun intentionOpposition(e: EngagementVoyage): String = famille(e) + "opposition"

    fun famille(e: EngagementVoyage): String = "engagement-voyage:${e.sortieId}:${e.participantId}:"
}

suspend fun ApiClient.engagementsVoyage(): List<EngagementVoyage> =
    get("/voyages-engagements", ListSerializer(EngagementVoyage.serializer()))

suspend fun ApiClient.signerEngagementVoyage(e: EngagementVoyage, decision: String, cle: String? = null): EtatEngagementVoyage =
    post(
        "/voyages/${ApiClient.seg(e.sortieId)}/engagement/${ApiClient.seg(e.participantId)}/signer",
        // Le prix affiché accompagne l'acceptation (pas le refus) : le serveur refuse si le prix a changé depuis.
        json.encodeToString(DecisionEngagement.serializer(), DecisionEngagement(decision, if (decision == "accepte") e.prixCentimes else null)),
        EtatEngagementVoyage.serializer(),
        cle = cle,
    )

/** Le titulaire s'oppose tant qu'il n'a pas signé : la direction tranche. 204. */
suspend fun ApiClient.opposerEngagementVoyage(e: EngagementVoyage, cle: String? = null) {
    postSansReponse("/voyages/${ApiClient.seg(e.sortieId)}/engagement/${ApiClient.seg(e.participantId)}/opposition", "{}", cle)
}
