package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Réviser une note » (socle 21, V7, élève et famille) : demander la révision d'une note publiée par un message tracé au
// professeur, suivre la réponse, retirer une demande restée ouverte. Mêmes routes que le web : `GET /eva/v7/eleves/{id}/revisions`,
// `POST /eva/v7/revisions`, `POST /eva/v7/revisions/{id}/retirer` (`ent-types/src/evaluations_v7.rs` : `RevisionDto`,
// `DemanderRevisionBody`). Le serveur juge tout : lien parent-enfant et droit « voir les notes », note publiée, une seule demande
// ouverte par évaluation, longueur du message. L'appli ne calcule aucune règle ; rien n'est gardé hors ligne (`/eva/v7/`).

/** Une demande de révision vue par son auteur (`etat` : `ouverte`, `repondue`, `retiree`). */
@Serializable
data class RevisionNote(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("evaluation_id") val evaluationId: String,
    @SerialName("evaluation_titre") val evaluationTitre: String,
    @SerialName("matiere_libelle") val matiereLibelle: String,
    val message: String,
    val etat: String,
    @SerialName("cree_le") val creeLe: String,
    val reponse: String? = null,
    @SerialName("repondue_le") val repondueLe: String? = null,
)

@Serializable
data class RevisionSaisie(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("evaluation_id") val evaluationId: String,
    val message: String,
)

/** Une évaluation dont la révision peut être demandée (le serveur l'a marquée `revision_possible`). */
data class EvaluationRevisable(val evaluationId: String, val titre: String, val matiere: String, val dateEval: String)

object RevisionsNotes {
    val MODULE = Module("REVISIONS_NOTES", "Réviser une note", 177, "notes")

    /** L'élève et la famille ; le serveur refuse l'enfant sans droit aux notes. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE }

    /** Bornes du message, rappelées à l'écran ; le serveur reste juge (3 à 1 000 caractères). */
    const val MESSAGE_MIN = 3
    const val MESSAGE_MAX = 1000

    const val DEMANDEE = "Votre demande est envoyée au professeur."
    const val RETIREE = "La demande est retirée."
    const val AUCUNE = "Aucune demande de révision."
    const val AUCUNE_POSSIBLE = "Aucune note ne peut être soumise à révision pour le moment."

    /** Message nettoyé, ou `null` s'il est trop court ou trop long (pour griser le bouton, sans remplacer le contrôle serveur). */
    fun message(texte: String): String? = texte.trim().takeIf { it.length in MESSAGE_MIN..MESSAGE_MAX }

    fun libelleEtat(etat: String): String = when (etat) {
        "ouverte" -> "En attente de réponse"
        "repondue" -> "Réponse reçue"
        "retiree" -> "Demande retirée"
        else -> "Demande"
    }

    /** Seule une demande encore ouverte peut être retirée. */
    fun retirable(r: RevisionNote): Boolean = r.etat == "ouverte"

    /** Les demandes ouvertes d'abord, puis les plus récentes (dates ISO) ; ordre stable. */
    fun trier(l: List<RevisionNote>): List<RevisionNote> =
        l.sortedWith(compareBy<RevisionNote> { !retirable(it) }.thenByDescending { it.creeLe }.thenBy { it.id })

    /** Évaluations proposables : `revision_possible` côté serveur et aucune demande déjà ouverte pour elles. */
    fun demandables(releve: ReleveV7, revisions: List<RevisionNote>): List<EvaluationRevisable> {
        val ouvertes = revisions.filter { retirable(it) }.map { it.evaluationId }.toSet()
        return releve.matieres.flatMap { m ->
            m.resultats.filter { it.revisionPossible && it.evaluationId !in ouvertes }
                .map { EvaluationRevisable(it.evaluationId, it.titre, m.matiereLibelle, it.dateEval) }
        }
    }

    fun intention(verbe: String, cle: String): String = "revisions-notes-$verbe:$cle"

    /** Le message fait partie de l'intention : le corriger après un échec réseau est une autre demande (autre clé). */
    fun intentionDemander(s: RevisionSaisie) = familleDemander(s) + s.message

    fun familleDemander(s: RevisionSaisie) = intention("demander", "${s.eleveId}:${s.evaluationId}:")
}

suspend fun ApiClient.revisionsEleve(eleveId: String): List<RevisionNote> =
    get("/eva/v7/eleves/${ApiClient.seg(eleveId)}/revisions", ListSerializer(RevisionNote.serializer()))

/** `cle` : clé d'idempotence de l'intention, rejouée en cas de doute (une seule demande est créée). */
suspend fun ApiClient.demanderRevision(corps: RevisionSaisie, cle: String? = null): RevisionNote =
    post("/eva/v7/revisions", json.encodeToString(RevisionSaisie.serializer(), corps), RevisionNote.serializer(), cle = cle)

suspend fun ApiClient.retirerRevision(id: String, cle: String? = null) {
    postSansReponse("/eva/v7/revisions/${ApiClient.seg(id)}/retirer", "{}", cle)
}
