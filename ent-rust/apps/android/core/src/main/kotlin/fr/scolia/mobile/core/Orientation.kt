package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Orientation (socle 37), lecture seule pour l'élève et la famille ----------
// Sources : `ent-api/src/orientation_or3.rs` (`/orientation/eleves/{id}/rencontres`, `/orientation/eleves/{id}/entretiens`).
// L'élève et la famille suivent la rencontre obligatoire (3e, 2de) et les entretiens d'orientation. Le serveur juge tout : la
// famille ne lit jamais les points abordés, seulement les suites que l'équipe a choisi de partager (R-OR20). Les réponses,
// la saisie des vœux et le carnet restent sur le web (D-003).

/** `GET /orientation/eleves/{id}/rencontres` : la rencontre obligatoire de l'élève. */
@Serializable
data class RencontreOrientation(
    val id: String,
    /** `attendue`, `proposee`, `confirmee`, `faite`, `refusee` ou `impossible`. */
    val etat: String,
    @SerialName("prevue_le") val prevueLe: String? = null,
    @SerialName("faite_le") val faiteLe: String? = null,
    val motif: String? = null,
)

/** `GET /orientation/eleves/{id}/entretiens` : un entretien d'orientation, sans les points abordés pour la famille. */
@Serializable
data class EntretienOrientation(
    val id: String,
    val motif: String,
    /** `demande`, `planifie`, `tenu` ou `annule`. */
    val etat: String,
    @SerialName("prevu_le") val prevuLe: String? = null,
    val lieu: String? = null,
    @SerialName("suites_convenues") val suitesConvenues: String? = null,
    @SerialName("suites_publiees") val suitesPubliees: Boolean = false,
    @SerialName("tenu_le") val tenuLe: String? = null,
)

/** Libellés et règle de visibilité (identiques au web, `ent-web-app/src/modules/orientation/modele.rs`). */
object Orientation {
    val MODULE = Module("ORIENTATION", "Orientation", 197, "liste")

    /** Visible de l'élève et de la famille ; le serveur reste seul juge de chaque appel. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE }

    fun libelleRencontre(etat: String) = when (etat) {
        "attendue" -> "À proposer"
        "proposee" -> "Proposée : à confirmer"
        "confirmee" -> "Confirmée"
        "faite" -> "Faite"
        "refusee" -> "Refusée"
        "impossible" -> "Impossible"
        else -> etat
    }

    fun libelleEntretien(etat: String) = when (etat) {
        "demande" -> "Demandé"
        "planifie" -> "Planifié"
        "tenu" -> "Tenu"
        "annule" -> "Annulé"
        else -> etat
    }

    /** Les suites ne s'affichent que si l'équipe les a partagées. */
    fun suitesVisibles(e: EntretienOrientation): String? = e.suitesConvenues?.takeIf { e.suitesPubliees && it.isNotBlank() }
}

// ---------- Appels (lecture seule) ----------

suspend fun ApiClient.rencontresOrientation(eleve: String): List<RencontreOrientation> =
    get("/orientation/eleves/${ApiClient.q(eleve)}/rencontres", ListSerializer(RencontreOrientation.serializer()))

suspend fun ApiClient.entretiensOrientation(eleve: String): List<EntretienOrientation> =
    get("/orientation/eleves/${ApiClient.q(eleve)}/entretiens", ListSerializer(EntretienOrientation.serializer()))
