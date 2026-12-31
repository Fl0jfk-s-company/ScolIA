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

/** `GET /orientation/carnet` : une entrée du carnet d'orientation de l'élève. */
@Serializable
data class EntreeCarnetOrientation(
    val id: String,
    val nature: String,
    val titre: String,
    val contenu: String? = null,
    /** `privee`, `partagee_equipe` ou `partagee_famille`. */
    val visibilite: String,
    @SerialName("modifie_le") val modifieLe: String,
    val version: Int = 1,
    val commentaires: List<CommentaireCarnetOrientation> = emptyList(),
)

@Serializable
data class CommentaireCarnetOrientation(val id: String, val texte: String, @SerialName("cree_le") val creeLe: String)

/** `POST /orientation/carnet` : l'élève écrit dans son carnet. */
@Serializable
data class NouvelleEntreeCarnetBody(val nature: String, val titre: String, val contenu: String? = null, val visibilite: String)

/** `POST /orientation/rencontres/{id}/reponse` : la famille accepte la date proposée, ou la décline avec un motif obligatoire. */
@Serializable
data class ReponseRencontreBody(val accepte: Boolean, val motif: String? = null)

/** Libellés et règle de visibilité (identiques au web, `ent-web-app/src/modules/orientation/modele.rs`). */
object Orientation {
    val MODULE = Module("ORIENTATION", "Orientation", 197, "liste")

    /** Visible de l'élève, de la famille et des personnels qui peuvent encadrer une activité (pointage) ; le serveur juge. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE ||
            (c.profil == Profil.PERSONNEL && (c.enseigne || c.droits.any { it.action == "orientation.gerer" || it.action == "orientation.suivre" }))
    }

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

    /** Natures proposées à la saisie mobile ; « formation » et « document » exigent un choix du catalogue : web. */
    val NATURES_CARNET = listOf("reflexion" to "Une réflexion", "interet" to "Un centre d'intérêt", "retour_activite" to "Retour sur une activité")
    val VISIBILITES_CARNET = listOf("privee" to "Moi seul", "partagee_equipe" to "L'équipe éducative", "partagee_famille" to "Ma famille")

    fun libelleNatureCarnet(c: String) = NATURES_CARNET.firstOrNull { it.first == c }?.second ?: when (c) {
        "document" -> "Un document"
        "formation" -> "Une formation"
        else -> c
    }

    fun libelleVisibiliteCarnet(c: String) = VISIBILITES_CARNET.firstOrNull { it.first == c }?.second ?: c

    /** Le carnet s'écrit par l'élève (titre de 200 caractères au plus, contenu de 4000) ; le serveur juge aussi. */
    fun entreeValide(titre: String, contenu: String) = titre.trim().let { it.isNotEmpty() && it.length <= 200 } && contenu.trim().length <= 4000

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

/** `GET /orientation/carnet` : pour l'élève, son carnet ; pour la famille (`eleve` renseigné), ce que l'élève lui partage. */
suspend fun ApiClient.carnetOrientation(eleve: String? = null): List<EntreeCarnetOrientation> =
    get(if (eleve == null) "/orientation/carnet" else "/orientation/carnet?eleve_id=${ApiClient.q(eleve)}", ListSerializer(EntreeCarnetOrientation.serializer()))

/** `POST /orientation/carnet` (201). `cle` rejouée après une coupure : aucune entrée en double. */
suspend fun ApiClient.ecrireCarnetOrientation(corps: NouvelleEntreeCarnetBody, cle: String? = null) {
    envoyerSansReponse("POST", "/orientation/carnet", json.encodeToString(NouvelleEntreeCarnetBody.serializer(), corps), cle)
}
