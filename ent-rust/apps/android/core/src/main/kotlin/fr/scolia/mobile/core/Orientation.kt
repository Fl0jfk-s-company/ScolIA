package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Orientation (socle 37) : lecture pour l'élève et la famille, réponse de la famille à la rencontre ----------
// Sources : `ent-api/src/orientation_or3.rs` (`/orientation/eleves/{id}/rencontres`, `/orientation/eleves/{id}/entretiens`).
// L'élève et la famille suivent la rencontre obligatoire (3e, 2de) et les entretiens d'orientation. Le serveur juge tout : la
// famille ne lit jamais les points abordés, seulement les suites que l'équipe a choisi de partager (R-OR20). Les réponses,
// la saisie des vœux et le carnet restent sur le web (D-003) ; seule la réponse de la famille à la date proposée se fait ici.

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

/** `POST /orientation/rencontres/{id}/reponse` : la famille accepte la date proposée, ou la décline avec un motif obligatoire. */
@Serializable
data class ReponseRencontreBody(val accepte: Boolean, val motif: String? = null)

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

    /** Seule une rencontre dont une date est proposée appelle une réponse, et seule la famille la donne. */
    fun repondable(r: RencontreOrientation, profil: Profil) = profil == Profil.FAMILLE && r.etat == "proposee"

    /** Un refus porte un motif de 500 caractères au plus (le serveur juge aussi). */
    fun motifValide(motif: String): Boolean = motif.trim().let { it.isNotEmpty() && it.length <= 500 }

    /** Les suites ne s'affichent que si l'équipe les a partagées. */
    fun suitesVisibles(e: EntretienOrientation): String? = e.suitesConvenues?.takeIf { e.suitesPubliees && it.isNotBlank() }
}

// ---------- Appels ----------

suspend fun ApiClient.rencontresOrientation(eleve: String): List<RencontreOrientation> =
    get("/orientation/eleves/${ApiClient.q(eleve)}/rencontres", ListSerializer(RencontreOrientation.serializer()))

suspend fun ApiClient.entretiensOrientation(eleve: String): List<EntretienOrientation> =
    get("/orientation/eleves/${ApiClient.q(eleve)}/entretiens", ListSerializer(EntretienOrientation.serializer()))

/** `POST /orientation/rencontres/{id}/reponse` (204). `cle` rejouée après une coupure : aucune double réponse. */
suspend fun ApiClient.repondreRencontreOrientation(id: String, accepte: Boolean, motif: String? = null, cle: String? = null) {
    envoyerSansReponse(
        "POST", "/orientation/rencontres/${ApiClient.seg(id)}/reponse",
        json.encodeToString(ReponseRencontreBody.serializer(), ReponseRencontreBody(accepte, motif?.trim()?.takeIf { it.isNotEmpty() })), cle,
    )
}
