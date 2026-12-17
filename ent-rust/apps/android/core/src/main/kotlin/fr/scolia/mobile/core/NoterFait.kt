package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/**
 * « Noter un fait » (discipline, socle 13, lot D1) : logique d'écran pure. Le serveur décide de tout (droit
 * `discipline.observer`, portée sur l'élève, contenu visible de la famille) ; ici on borne la saisie et on dit les choses
 * en clair. Une observation positive est visible de la famille par défaut, une négative non : on ne l'envoie que si le
 * professeur a choisi, sinon le réglage de l'établissement s'applique.
 */
object NoterFait {
    const val TEXTE_MAX = 300

    enum class Sens(val code: String, val libelle: String) {
        POSITIVE("positive", "Positive"),
        NEGATIVE("negative", "À signaler"),
    }

    /** Texte tel que le serveur le recevra : espaces de bord retirés. */
    fun texte(saisie: String): String = saisie.trim()

    fun erreurTexte(saisie: String): String? {
        val t = texte(saisie)
        return when {
            t.isEmpty() -> "Écris ce que tu as constaté."
            t.codePointCount(0, t.length) > TEXTE_MAX -> "$TEXTE_MAX caractères au plus."
            else -> null
        }
    }

    /** Catégories proposées : les actives seulement, dans l'ordre de l'établissement. */
    fun categories(liste: List<CategorieFait>): List<CategorieFait> =
        liste.filter { it.actif }.sortedWith(compareBy({ it.ordre }, { it.libelle }))

    /** Corps à envoyer ; `null` si la saisie est invalide. */
    fun corps(eleveId: String, sens: Sens, categorieId: String?, texte: String, visibleFamille: Boolean?): ObservationBody? {
        if (erreurTexte(texte) != null) return null
        return ObservationBody(listOf(eleveId), sens.code, categorieId, texte(texte), visibleFamille)
    }

    /** Intention de l'envoi : la clé d'idempotence est gardée après une coupure, donc elle suit le contenu (un fait modifié est un autre fait). */
    fun intention(c: ObservationBody): String =
        "observer:${c.eleves.joinToString(",")}:${c.sens}|${c.categorieId.orEmpty()}|${c.visibleFamille}|${c.texte}"

    const val MESSAGE_COUPURE = "Le fait n'est peut-être pas parti. Réessaie : il ne sera pas noté deux fois."

    fun confirmation(sens: Sens, visibleFamille: Boolean?, nom: String): String {
        val famille = when (visibleFamille) {
            true -> "La famille le verra."
            false -> "La famille ne le verra pas."
            null -> if (sens == Sens.POSITIVE) "La famille le verra, sauf réglage contraire de l'établissement." else "La famille ne le verra pas, sauf réglage contraire de l'établissement."
        }
        return "Noter ce fait pour $nom ? $famille"
    }
}

// ---------- Discipline : noter un fait (socle 13, lot D1) ----------
// Source : `ent-types/src/discipline_d1.rs`, `ent-db::discipline_d1` (`CategorieFait`, `Observation`).

/** Une catégorie de fait de l'établissement. Les drapeaux légaux (engagement, conseil) restent au serveur. */
@Serializable
data class CategorieFait(
    val id: String,
    @SerialName("code_scolia") val codeScolia: String,
    val libelle: String,
    val actif: Boolean = true,
    val ordre: Int = 0,
)

/** Corps de `POST /discipline/observations` : `sens` = `positive` ou `negative` ; `visible_famille` absent = réglage de l'établissement. */
@Serializable
data class ObservationBody(
    val eleves: List<String>,
    val sens: String,
    @SerialName("categorie_id") val categorieId: String? = null,
    val texte: String,
    @SerialName("visible_famille") val visibleFamille: Boolean? = null,
)

/** L'observation enregistrée pour un élève. */
@Serializable
data class ObservationFait(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val sens: String,
    @SerialName("categorie_id") val categorieId: String? = null,
    val texte: String,
    @SerialName("visible_famille") val visibleFamille: Boolean = false,
    val etat: String = "",
)

// ---------- Discipline : noter un fait (socle 13, lot D1) ----------

/** Catégories de faits de l'établissement (liste d'établissement, jamais saisie libre) ; inactives comprises. */
suspend fun ApiClient.categoriesDiscipline(): List<CategorieFait> =
    get("/discipline/categories", ListSerializer(CategorieFait.serializer()))

/** Observation sur un ou plusieurs élèves (201 : une observation par élève). Le serveur juge portée et contenu. */
suspend fun ApiClient.noterFait(body: ObservationBody, cle: String? = null): List<ObservationFait> =
    post("/discipline/observations", json.encodeToString(ObservationBody.serializer(), body), ListSerializer(ObservationFait.serializer()), cle = cle)
