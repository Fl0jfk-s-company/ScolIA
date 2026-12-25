package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Sorties : autorisation » (socle 42, lot VE-A, côté famille) : le titulaire lit l'invitation d'une sortie pour son enfant,
// accepte ou refuse, ou signale son désaccord avec l'autre responsable (la direction tranche). Suite de « Sorties et voyages »
// (`Sorties.kt`, lecture du détail) : le parcours des autorisations quitte le web.
// Sources : `ent-db/src/voyages_engagement.rs` (`EngagementFamille`) ; routes `GET /voyages-engagements`,
// `GET /voyages/{id}/engagement/{participant}` (ouvre l'invitation : le serveur trace la lecture), `POST …/signer`
// (`{decision: accepte|refuse}`) et `POST …/opposition` (204). Le détail de la sortie vient de `GET /voyages/famille/{id}`.
// Le serveur juge tout : titulaire de l'enfant, campagne ouverte, une seule décision par titulaire, autorité parentale,
// opposition. Il ne dit jamais à un titulaire ce que l'autre a décidé : l'appli n'en montre rien. Rien en cache hors ligne.
// L'ajout au calendrier (`…/calendrier`, .ics) et les paiements restent sur le web.

/** Une invitation de sortie pour un enfant du compte : trame fixe. */
@Serializable
data class EngagementSortie(
    @SerialName("sortie_id") val sortieId: String,
    @SerialName("participant_id") val participantId: String,
    val titre: String,
    /** Instants UTC (ISO 8601). */
    val debut: String,
    val fin: String,
    @SerialName("point_rendez_vous") val pointRendezVous: String? = null,
    @SerialName("enfant_prenom") val enfantPrenom: String,
    /** `accepte`, `refuse` ou absent tant que rien n'est signé. */
    val decision: String? = null,
    /** Une décision est possible (campagne ouverte, rien de signé par ce titulaire). */
    val signable: Boolean = false,
    @SerialName("destination_libelle") val destinationLibelle: String? = null,
    /** Participation demandée par élève, en centimes ; absente si aucun prix n'est annoncé. */
    @SerialName("prix_centimes") val prixCentimes: Long? = null,
    @SerialName("paiement_modalites") val paiementModalites: String? = null,
)

/** Corps de `POST …/signer`. */
@Serializable
data class DecisionEngagementBody(
    val decision: String,
    /** Prix affiché à la famille : le serveur refuse l'accord si le prix a changé depuis. */
    @SerialName("prix_centimes") val prixCentimes: Long? = null,
)

/** Réponse de `POST …/signer` : l'état de l'exigence côté serveur. */
@Serializable
data class EtatEngagement(val etat: String = "")

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object SortiesAutorisation {
    val MODULE = Module("SORTIES_AUTORISATION", "Sorties : autorisations", 177, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    const val CHEMIN_LISTE = "/voyages-engagements"

    const val ACCEPTER = "accepte"
    const val REFUSER = "refuse"

    const val AUCUNE = "Aucune autorisation de sortie n'est attendue pour le moment."
    const val ACCEPTE = "Votre accord est enregistré."
    const val REFUSE = "Votre refus est enregistré."
    const val OPPOSE = "Votre opposition est transmise à la direction."
    const val NOTE_OPPOSITION =
        "Votre opposition bloque l'inscription de votre enfant jusqu'à la décision de la " +
            "direction. L'autre responsable n'est pas prévenu de votre position."
    /** Message unique en cas de refus de l'opposition : le texte du serveur laisserait deviner la position de l'autre responsable. */
    const val ECHEC_OPPOSITION = "Votre opposition n'a pas pu être enregistrée. Si vous refusez la sortie, utilisez « Je refuse »."
    const val MENTION_WEB = "L'ajout au calendrier et les paiements se font sur le web."
    const val DETAIL_INDISPONIBLE = "Le détail de la sortie n'est pas disponible pour le moment."

    private fun base(sortieId: String, participantId: String) =
        "/voyages/${ApiClient.seg(sortieId)}/engagement/${ApiClient.seg(participantId)}"

    fun cheminLire(e: EngagementSortie) = base(e.sortieId, e.participantId)

    fun cheminSigner(e: EngagementSortie) = base(e.sortieId, e.participantId) + "/signer"

    fun cheminOpposition(e: EngagementSortie) = base(e.sortieId, e.participantId) + "/opposition"

    /** À signer d'abord (plus proche départ en tête), puis les sorties déjà signées ; ordre stable. */
    fun ordonner(l: List<EngagementSortie>): List<EngagementSortie> =
        l.sortedWith(compareBy<EngagementSortie> { !aSigner(it) }.thenBy { it.debut }.thenBy { it.enfantPrenom }.thenBy { it.participantId })

    /** Une décision reste à prendre. */
    fun aSigner(e: EngagementSortie) = e.signable && e.decision == null

    fun nombreASigner(l: List<EngagementSortie>) = l.count(::aSigner)

    /** « Accepté », « Refusé », « À signer » ou « En attente de l'établissement » (campagne pas encore ouverte ou close). */
    fun libelleDecision(e: EngagementSortie): String = when (e.decision) {
        "accepte" -> "Accepté"
        "refuse" -> "Refusé"
        else -> if (e.signable) "À signer" else "En attente de l'établissement"
    }

    /** Titre de carte : « Sortie au musée — Léa ». */
    fun titre(e: EngagementSortie) = "${e.titre} — ${e.enfantPrenom}"

    /** « Participation : 120,00 € par élève », ou rien si aucun prix n'est annoncé. */
    fun prix(e: EngagementSortie): String? = e.prixCentimes?.let { "Participation : ${FacturesFamille.euros(it)} par élève" }

    /** Période, destination, rendez-vous, prix et paiement en lignes courtes. */
    fun lignes(e: EngagementSortie): List<String> = buildList {
        add(Sorties.periode(e.debut, e.fin))
        e.destinationLibelle?.trim()?.takeIf { it.isNotEmpty() }?.let { add(it) }
        e.pointRendezVous?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Rendez-vous : $it") }
        prix(e)?.let { add(it) }
        e.paiementModalites?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Paiement : $it") }
    }

    /** Question posée avant de signer ; le geste vaut signature. */
    fun questionSignature(e: EngagementSortie, decision: String): String {
        val verbe = if (decision == ACCEPTER) "autorisez" else "refusez"
        return "Vous $verbe ${e.enfantPrenom} à participer à « ${e.titre} » (${Sorties.periode(e.debut, e.fin)}). " +
            (if (decision == ACCEPTER) prix(e)?.let { "$it. " }.orEmpty() else "") +
            "La décision est définitive : elle ne peut plus être modifiée depuis l'appli."
    }

    fun messageSucces(decision: String) = if (decision == ACCEPTER) ACCEPTE else REFUSE

    /** Un accord porte sur un prix : si le prix change, c'est une autre intention (autre clé). */
    fun intention(verbe: String, e: EngagementSortie) =
        "sortie-autorisation-$verbe:${e.sortieId}:${e.participantId}" +
            (if (verbe == ACCEPTER) e.prixCentimes?.let { ":$it" }.orEmpty() else "")

    fun corps(e: EngagementSortie, decision: String) = DecisionEngagementBody(decision, if (decision == ACCEPTER) e.prixCentimes else null)
}

// ---------- Appels ----------

/** `GET /voyages-engagements` : les invitations de sortie des enfants du compte. */
suspend fun ApiClient.engagementsSorties(): List<EngagementSortie> =
    get(SortiesAutorisation.CHEMIN_LISTE, ListSerializer(EngagementSortie.serializer()))

/** Ouvre l'invitation (le serveur trace la lecture ; « introuvable » si l'enfant n'est pas le sien). */
suspend fun ApiClient.lireEngagementSortie(e: EngagementSortie): EngagementSortie =
    get(SortiesAutorisation.cheminLire(e), EngagementSortie.serializer())

/** Signe `accepte` ou `refuse` pour l'enfant ; une seule décision par titulaire (le serveur refuse la seconde). */
suspend fun ApiClient.signerEngagementSortie(e: EngagementSortie, decision: String, cle: String? = null): EtatEngagement =
    post(
        SortiesAutorisation.cheminSigner(e),
        json.encodeToString(DecisionEngagementBody.serializer(), SortiesAutorisation.corps(e, decision)),
        EtatEngagement.serializer(),
        cle = cle,
    )

/** S'oppose à l'inscription (désaccord avec l'autre responsable) : la direction tranche. Réponse vide (204). */
suspend fun ApiClient.opposerEngagementSortie(e: EngagementSortie, cle: String? = null) {
    postSansReponse(SortiesAutorisation.cheminOpposition(e), "{}", cle)
}

