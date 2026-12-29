package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.util.Locale

// ---------- Exercices à correction automatique (socle 20, C10), côté élève ----------
// Sources : `ent-types/src/cahier_c10.rs`, `ent-db/src/cahier_c10.rs`. Miroir de `exercices.rs` / `modele_c10.rs` (web).
// Le serveur décide de tout : tentatives, durée accordée, correction (R-C31) et appareil qui a la main. Un score est une
// proposition, pas une note. Rien n'est gardé hors ligne.

@Serializable
data class ExerciceEleve(
    @SerialName("exercice_id") val exerciceId: String,
    val titre: String = "",
    val consigne: String = "",
    @SerialName("nb_questions") val nbQuestions: Int = 0,
    val bareme: Double = 0.0,
    @SerialName("tentatives_max") val tentativesMax: Int = 1,
    @SerialName("tentatives_faites") val tentativesFaites: Int = 0,
    @SerialName("duree_accordee_min") val dureeAccordeeMin: Int? = null,
    val correction: String = "",
    @SerialName("tentative_ouverte_id") val tentativeOuverteId: String? = null,
    @SerialName("dernier_score") val dernierScore: Double? = null,
    @SerialName("peut_commencer") val peutCommencer: Boolean = false,
)

@Serializable
data class ChoixSujet(val id: String, val libelle: String = "")

@Serializable
data class QuestionSujet(
    val id: String,
    val rang: Int = 0,
    val type: String,
    val enonce: String = "",
    val points: Double = 0.0,
    val choix: List<ChoixSujet> = emptyList(),
    val propositions: List<String> = emptyList(),
    @SerialName("nb_trous") val nbTrous: Int = 0,
)

/** Élément d'une réponse : un choix retenu, une valeur saisie, et le rang (trou ou position). */
@Serializable
data class ElementReponse(
    val rang: Int = 1,
    @SerialName("choix_id") val choixId: String? = null,
    val valeur: String? = null,
)

@Serializable
data class ReponseSaisie(@SerialName("question_id") val questionId: String, val elements: List<ElementReponse> = emptyList())

@Serializable
data class ReponseAttendue(val trou: Int = 1, val valeur: String = "")

@Serializable
data class CorrectionExercice(
    @SerialName("question_id") val questionId: String,
    val correcte: Boolean = false,
    val points: Double = 0.0,
    @SerialName("choix_corrects") val choixCorrects: List<String> = emptyList(),
    val appariements: List<ElementReponse> = emptyList(),
    @SerialName("ordre_attendu") val ordreAttendu: List<String> = emptyList(),
    @SerialName("reponses_acceptees") val reponsesAcceptees: List<ReponseAttendue> = emptyList(),
    val explication: String? = null,
    val complete: Boolean = false,
)

@Serializable
data class TentativeExercice(
    val id: String,
    val titre: String = "",
    val consigne: String = "",
    val numero: Int = 1,
    @SerialName("terminee_le") val termineeLe: String? = null,
    @SerialName("terminee_par") val termineePar: String? = null,
    @SerialName("secondes_restantes") val secondesRestantes: Long? = null,
    val questions: List<QuestionSujet> = emptyList(),
    val reponses: List<ReponseSaisie> = emptyList(),
    @SerialName("score_propose") val scorePropose: Double? = null,
    val bareme: Double = 0.0,
    val corrections: List<CorrectionExercice> = emptyList(),
)

@Serializable
data class AppareilExercice(val appareil: String)

@Serializable
data class ReponseExercice(val appareil: String, val elements: List<ElementReponse>)

@Serializable
data class ReponseEnregistree(
    @SerialName("question_id") val questionId: String,
    val correction: CorrectionExercice? = null,
)

/** Espaces de bord retirés juste avant l'envoi (la saisie en cours les garde). */
fun epurer(e: List<ElementReponse>): List<ElementReponse> =
    e.map { it.copy(valeur = it.valeur?.trim()) }.filter { it.choixId != null || !it.valeur.isNullOrEmpty() }

/** Logique d'écran pure (testée hors Android). */
object ExercicesRegles {
    fun nombre(x: Double): String =
        if (x == Math.floor(x)) x.toLong().toString() else String.format(Locale.FRANCE, "%.2f", x).trimEnd('0')

    fun points(p: Double): String = "${nombre(p)} point${if (p >= 2) "s" else ""}"

    fun score(s: Double, bareme: Double): String = "${nombre(s)} / ${nombre(bareme)}"

    fun minuteur(secondes: Long): String = String.format(Locale.ROOT, "%d:%02d", maxOf(secondes, 0) / 60, maxOf(secondes, 0) % 60)

    /** Libellé du bouton, `null` si l'élève ne peut plus rien faire. */
    fun action(e: ExerciceEleve): String? = when {
        e.tentativeOuverteId != null -> "Reprendre"
        !e.peutCommencer -> null
        e.tentativesFaites > 0 -> "Recommencer"
        else -> "Commencer"
    }

    fun tentatives(e: ExerciceEleve): String = "${e.tentativesFaites} tentative(s) faite(s) sur ${e.tentativesMax}"

    fun elementsChoix(retenus: Collection<String>) = retenus.map { ElementReponse(1, it, null) }

    fun elementsTexte(texte: String) = if (texte.isEmpty()) emptyList() else listOf(ElementReponse(1, null, texte))

    fun elementsTrous(valeurs: List<String>) =
        valeurs.mapIndexedNotNull { i, v -> v.takeIf { it.isNotEmpty() }?.let { ElementReponse(i + 1, null, it) } }

    fun elementsAssociation(paires: Map<String, String>) =
        paires.filterValues { it.isNotEmpty() }.map { ElementReponse(1, it.key, it.value) }

    /** Mise en ordre : la position (1 à n) de chaque élément ; `null` si une position sert deux fois. */
    fun elementsOrdre(positions: Map<String, Int>): List<ElementReponse>? {
        if (positions.values.toSet().size != positions.size) return null
        return positions.map { ElementReponse(it.value, it.key, null) }.sortedBy { it.rang }
    }

    fun choixRetenus(e: List<ElementReponse>): Set<String> = e.mapNotNull { it.choixId }.toSet()

    fun texteSaisi(e: List<ElementReponse>): String = e.firstNotNullOfOrNull { it.valeur } ?: ""

    fun trousSaisis(nb: Int, e: List<ElementReponse>): List<String> =
        List(maxOf(nb, 0)) { i -> e.firstOrNull { it.rang == i + 1 }?.valeur ?: "" }

    fun paires(e: List<ElementReponse>): Map<String, String> =
        e.mapNotNull { x -> x.choixId?.let { c -> x.valeur?.let { c to it } } }.toMap()

    fun positions(e: List<ElementReponse>): Map<String, Int> = e.mapNotNull { x -> x.choixId?.let { it to x.rang } }.toMap()

    fun repondues(questions: List<QuestionSujet>, reponses: Map<String, List<ElementReponse>>): Int =
        questions.count { !reponses[it.id].isNullOrEmpty() }

    fun verdict(c: CorrectionExercice): String = when {
        c.correcte -> "Correct : ${points(c.points)}."
        c.points > 0 -> "Partiellement correct : ${points(c.points)}."
        else -> "Incorrect : 0 point."
    }

    /** Le corrigé en phrases, seulement si le serveur l'a servi en entier. */
    fun corrige(q: QuestionSujet, c: CorrectionExercice): List<String> {
        if (!c.complete) return emptyList()
        fun libelle(id: String) = q.choix.firstOrNull { it.id == id }?.libelle ?: ""
        val l = mutableListOf<String>()
        if (c.choixCorrects.isNotEmpty() && q.type != "ordre") l += "Bonne réponse : ${c.choixCorrects.joinToString(", ") { libelle(it) }}"
        c.appariements.forEach { a -> a.choixId?.let { l += "${libelle(it)} : ${a.valeur.orEmpty()}" } }
        if (c.ordreAttendu.isNotEmpty()) l += "Ordre attendu : ${c.ordreAttendu.joinToString(", ") { libelle(it) }}"
        if (c.reponsesAcceptees.isNotEmpty()) {
            l += "Réponse attendue : " + c.reponsesAcceptees.joinToString(", ") { if (q.nbTrous > 1) "trou ${it.trou} : ${it.valeur}" else it.valeur }
        }
        c.explication?.takeIf { it.isNotBlank() }?.let { l += it }
        return l
    }
}

// ---------- Appels ----------

suspend fun ApiClient.exercicesDuTravail(travailId: String): List<ExerciceEleve> =
    get("/cahier/c10/travaux/${ApiClient.seg(travailId)}/passation", ListSerializer(ExerciceEleve.serializer()))

/** Commencer (ou reprendre) : le jeton d'appareil, tiré au hasard, n'est gardé que le temps de la tentative. */
suspend fun ApiClient.commencerExercice(travailId: String, exerciceId: String, appareil: String): TentativeExercice =
    post(
        "/cahier/c10/travaux/${ApiClient.seg(travailId)}/exercices/${ApiClient.seg(exerciceId)}/tentatives",
        json.encodeToString(AppareilExercice.serializer(), AppareilExercice(appareil)),
        TentativeExercice.serializer(),
    )

suspend fun ApiClient.tentativeExercice(id: String): TentativeExercice =
    get("/cahier/c10/tentatives/${ApiClient.seg(id)}", TentativeExercice.serializer())

suspend fun ApiClient.repondreExercice(tentativeId: String, questionId: String, appareil: String, elements: List<ElementReponse>): ReponseEnregistree =
    put(
        "/cahier/c10/tentatives/${ApiClient.seg(tentativeId)}/reponses/${ApiClient.seg(questionId)}",
        json.encodeToString(ReponseExercice.serializer(), ReponseExercice(appareil, epurer(elements))),
        ReponseEnregistree.serializer(),
    )

suspend fun ApiClient.terminerExercice(tentativeId: String, appareil: String): TentativeExercice =
    post(
        "/cahier/c10/tentatives/${ApiClient.seg(tentativeId)}/terminer",
        json.encodeToString(AppareilExercice.serializer(), AppareilExercice(appareil)),
        TentativeExercice.serializer(),
    )
