package fr.scolia.mobile.core

import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Autorisation de voyage » (socle voyages, famille) : accepter ou refuser, pour son enfant, l'engagement d'une sortie ou d'un voyage.
// Sources : `ent-types/src/voyages.rs` (`EngagementFamilleDto`, `EtatEngagementDto`) ; routes `GET /voyages-engagements`,
// `POST /voyages/{id}/engagement/{participant}/signer` (corps `{decision}` : `accepte` ou `refuse`). Le serveur juge tout (lien
// parent-enfant, sortie ouverte, `signable`). Jamais gardé hors ligne. Les paiements et les pièces restent sur le web.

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
)

@Serializable
data class DecisionEngagement(val decision: String)

@Serializable
data class EtatEngagementVoyage(val etat: String)

object EngagementVoyageEcran {
    val MODULE = Module("ENGAGEMENT_VOYAGE", "Autorisation de voyage", 172, "valide")

    /** Les familles ; le serveur ne renvoie que les enfants dont la personne est titulaire. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    const val ACCEPTE = "Autorisation donnée."
    const val REFUSE = "Participation refusée."
    const val AUCUN = "Aucune autorisation de voyage à donner."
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

    fun phrase(decision: String): String = if (decision == "accepte") ACCEPTE else REFUSE

    fun intention(e: EngagementVoyage, decision: String): String = famille(e) + decision

    fun famille(e: EngagementVoyage): String = "engagement-voyage:${e.sortieId}:${e.participantId}:"
}

suspend fun ApiClient.engagementsVoyage(): List<EngagementVoyage> =
    get("/voyages-engagements", ListSerializer(EngagementVoyage.serializer()))

suspend fun ApiClient.signerEngagementVoyage(e: EngagementVoyage, decision: String, cle: String? = null): EtatEngagementVoyage =
    post(
        "/voyages/${ApiClient.seg(e.sortieId)}/engagement/${ApiClient.seg(e.participantId)}/signer",
        json.encodeToString(DecisionEngagement.serializer(), DecisionEngagement(decision)),
        EtatEngagementVoyage.serializer(),
        cle = cle,
    )
