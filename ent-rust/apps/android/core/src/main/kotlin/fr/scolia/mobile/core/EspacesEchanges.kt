package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Espaces : recherche, commentaires, signalement, casier et portfolio (socle 32) ----------
// Sources : `ent-db/src/espaces_echanges.rs`, `espaces_casier.rs`, `espaces_portfolio.rs`, `ent-api/src/espaces.rs`.
// La modération, la remise aux élèves et l'administration restent sur le web. Rien en cache hors ligne.

@Serializable
data class ResultatEspace(
    val id: String,
    val dossier: Boolean = false,
    @SerialName("espace_id") val espaceId: String,
    @SerialName("espace_libelle") val espaceLibelle: String = "",
    @SerialName("dossier_parent_id") val dossierParentId: String? = null,
    val nom: String,
)

@Serializable
data class CommentaireEspace(
    val id: String,
    @SerialName("parent_id") val parentId: String? = null,
    @SerialName("auteur_nom") val auteurNom: String = "",
    /** Absent : masqué ou retiré, et je ne peux pas le lire. */
    val texte: String? = null,
    val etat: String = "visible",
    @SerialName("a_moi") val aMoi: Boolean = false,
)

@Serializable
data class FilCommentaires(
    val ouverts: Boolean = true,
    @SerialName("peut_commenter") val peutCommenter: Boolean = false,
    val commentaires: List<CommentaireEspace> = emptyList(),
)

@Serializable
data class RemiseRecue(
    @SerialName("remise_id") val remiseId: String,
    val nom: String,
    val consigne: String? = null,
    @SerialName("de_nom") val deNom: String = "",
    @SerialName("recu_le") val recuLe: String = "",
    val ouvert: Boolean = false,
    val retire: Boolean = false,
)

@Serializable
data class TravailPortfolio(
    val id: String,
    val titre: String,
    val matiere: String? = null,
    val reflexion: String? = null,
    val visibilite: String = "moi",
)

@Serializable
data class PropositionPortfolio(
    val id: String,
    val nom: String,
    @SerialName("de_nom") val deNom: String = "",
    val message: String? = null,
)

@Serializable
data class Portfolio(
    val elements: List<TravailPortfolio> = emptyList(),
    val propositions: List<PropositionPortfolio> = emptyList(),
)

@Serializable
private data class LienCourt(val url: String, val nom: String = "")

object Echanges {
    val MOTIFS = listOf(
        "blessant" to "Propos blessants",
        "donnees_personnelles" to "Image ou données d'une personne",
        "illicite" to "Contenu illicite",
        "autre" to "Autre",
    )

    val VISIBILITES = listOf(
        "moi" to "Moi seulement",
        "mes_professeurs" to "Mes professeurs",
        "famille" to "Ma famille et mes professeurs",
    )

    /** Chaque commentaire suivi de ses réponses. */
    fun ordonner(liste: List<CommentaireEspace>): List<CommentaireEspace> =
        liste.filter { it.parentId == null }.flatMap { racine -> listOf(racine) + liste.filter { it.parentId == racine.id } }

    /** Ce qui s'affiche à la place d'un texte que je ne peux pas lire. */
    fun texte(c: CommentaireEspace): String = c.texte ?: if (c.etat == "masque") "Masqué par l'animateur." else "Retiré par son auteur."

    fun libelleVisibilite(code: String): String = VISIBILITES.firstOrNull { it.first == code }?.second ?: code
}

private fun enfantQ(nom: String, enfant: String?) = enfant?.let { "?$nom=${ApiClient.seg(it)}" }.orEmpty()

suspend fun ApiClient.rechercherEspaces(q: String): List<ResultatEspace> =
    get("/espaces/recherche?q=${ApiClient.q(q.trim())}", ListSerializer(ResultatEspace.serializer()))

suspend fun ApiClient.commentairesEspace(elementId: String): FilCommentaires =
    get("/espaces/elements/${ApiClient.seg(elementId)}/commentaires", FilCommentaires.serializer())

suspend fun ApiClient.commenterEspace(elementId: String, texte: String, parentId: String?, cle: String? = null): String =
    post(
        "/espaces/elements/${ApiClient.seg(elementId)}/commentaires",
        buildJsonObject {
            put("texte", texte)
            parentId?.let { put("parent_id", it) }
        }.toString(),
        String.serializer(),
        cle = cle,
    )

suspend fun ApiClient.retirerCommentaireEspace(commentaireId: String, cle: String? = null) {
    postSansReponse("/espaces/commentaires/${ApiClient.seg(commentaireId)}/retirer", cle = cle)
}

/** `cible` : `element` ou `commentaire`. */
suspend fun ApiClient.signalerEspace(cible: String, id: String, motif: String, cle: String? = null) {
    postSansReponse(
        "/espaces/signalements",
        buildJsonObject {
            put("cible_type", cible)
            put("cible_id", id)
            put("motif", motif)
        }.toString(),
        cle = cle,
    )
}

suspend fun ApiClient.casierRecu(enfant: String?): List<RemiseRecue> =
    get("/casier/recu${enfantQ("enfant", enfant)}", ListSerializer(RemiseRecue.serializer()))

/** Nom et octets d'une remise : un lien court, suivi aussitôt. */
suspend fun ApiClient.octetsRemise(remiseId: String, enfant: String?): Pair<String, ByteArray> {
    val lien = postSansCorps("/casier/recu/${ApiClient.seg(remiseId)}/lien${enfantQ("enfant", enfant)}", LienCourt.serializer())
    return lien.nom to octetsSignes(lien.url)
}

suspend fun ApiClient.portfolio(eleve: String?): Portfolio =
    get("/portfolio${enfantQ("eleve", eleve)}", Portfolio.serializer())

suspend fun ApiClient.octetsPortfolio(id: String, eleve: String?): Pair<String, ByteArray> {
    val lien = postSansCorps("/portfolio/${ApiClient.seg(id)}/lien${enfantQ("eleve", eleve)}", LienCourt.serializer())
    return lien.nom to octetsSignes(lien.url)
}

suspend fun ApiClient.verserAuPortfolio(elementId: String, titre: String, cle: String? = null): String =
    post(
        "/portfolio",
        buildJsonObject {
            put("element_id", elementId)
            put("titre", titre)
            put("visibilite", "moi")
        }.toString(),
        String.serializer(),
        cle = cle,
    )

suspend fun ApiClient.reglerPortfolio(t: TravailPortfolio, visibilite: String, cle: String? = null) {
    envoyerSansReponse(
        "PUT",
        "/portfolio/${ApiClient.seg(t.id)}",
        buildJsonObject {
            put("titre", t.titre)
            t.matiere?.let { put("matiere", it) }
            t.reflexion?.let { put("reflexion", it) }
            put("visibilite", visibilite)
        }.toString(),
        cle = cle,
    )
}

suspend fun ApiClient.retirerDuPortfolio(id: String, cle: String? = null) {
    deleteSansReponse("/portfolio/${ApiClient.seg(id)}", cle = cle)
}

suspend fun ApiClient.repondrePortfolio(propositionId: String, accepter: Boolean, cle: String? = null) {
    postSansReponse(
        "/portfolio/propositions/${ApiClient.seg(propositionId)}",
        buildJsonObject { put("accepter", accepter) }.toString(),
        cle = cle,
    )
}

// ---------- Module (registre) ----------

/** Ce qu'on m'a remis et mon portfolio (élève et famille). */
val MODULE_CASIER = Module("CASIER", "Casier et portfolio", 103, "liste")

val DECLARATION_CASIER = declarer(MODULE_CASIER) { it.profil == Profil.ELEVE || it.profil == Profil.FAMILLE }
