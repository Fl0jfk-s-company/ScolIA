package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Discipline (socle 13, lot D11) : élèves exclus de cours, arrivée à la vie scolaire (DIS-146) ----------
// Sources : `ent-api/src/discipline_d2.rs` (`exclusions_du_jour`, `confirmer_arrivee`). La vie scolaire voit tout le jour ;
// un professeur ne voit que ses propres exclusions (jugé par le serveur). Le motif n'est jamais servi : seulement le travail
// à faire. Un élève exclu qui n'arrive pas est le cas redouté : « pas encore arrivé » passe en premier. Lecture directe.

@Serializable
data class ExclusionCours(
    @SerialName("punition_id") val punitionId: String,
    val numero: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_nom") val eleveNom: String,
    val classe: String? = null,
    @SerialName("exclu_le") val excluLe: String,
    /** `seul`, `delegue` ou `adulte`. */
    @SerialName("accompagne_par") val accompagnePar: String,
    @SerialName("arrivee_le") val arriveeLe: String? = null,
    @SerialName("rapport_rendu") val rapportRendu: Boolean = false,
    val travail: String? = null,
)

object ExclusionsCours {
    val MODULE = Module("EXCLUSIONS_COURS", "Exclus de cours", 127, "valide")

    /** Vie scolaire : confirme l'arrivée (`discipline.retenues.gerer` ou `localisation.poser`). */
    val DECLARATION: DeclarationModule = declarer(MODULE, 14) { c ->
        c.profil == Profil.PERSONNEL && (c.a("discipline.retenues.gerer") || c.a("localisation.poser"))
    }

    fun libelleAccompagnement(a: String) = when (a) {
        "seul" -> "Seul"
        "delegue" -> "Accompagné d'un délégué"
        "adulte" -> "Accompagné d'un adulte"
        else -> a
    }

    fun heure(iso: String, fuseau: java.time.ZoneId = java.time.ZoneId.systemDefault()): String = EnvoiInfirmerie.heure(iso, fuseau)

    fun statut(e: ExclusionCours): String =
        if (e.arriveeLe == null) "Pas encore arrivé (exclu à ${heure(e.excluLe)})" else "Arrivé à ${heure(e.arriveeLe)}"

    fun detail(e: ExclusionCours): String = buildString {
        append(libelleAccompagnement(e.accompagnePar))
        if (e.rapportRendu) append(" · rapport rendu")
        e.travail?.takeIf { it.isNotBlank() }?.let { append(" · Travail : ").append(it) }
    }

    /** Les élèves pas encore arrivés d'abord (le plus ancien en premier), puis les arrivés. */
    fun ordonner(l: List<ExclusionCours>): List<ExclusionCours> =
        l.sortedWith(compareBy({ it.arriveeLe != null }, { it.excluLe }, { it.punitionId }))

    fun enAttente(l: List<ExclusionCours>) = l.count { it.arriveeLe == null }

    fun resume(l: List<ExclusionCours>): String = when {
        l.isEmpty() -> "Aucun élève exclu de cours aujourd'hui."
        enAttente(l) == 0 -> "Tous les élèves exclus sont arrivés."
        enAttente(l) == 1 -> "1 élève exclu n'est pas encore arrivé."
        else -> "${enAttente(l)} élèves exclus ne sont pas encore arrivés."
    }

    fun question(nom: String) = "Confirmer l'arrivée de $nom à la vie scolaire ?"
    const val MESSAGE_COUPURE = "La connexion a échoué : l'arrivée n'est peut-être pas enregistrée. Actualisez la liste avant de recommencer."
    fun intention(punitionId: String) = "exclusion-arrivee:$punitionId"
}

suspend fun ApiClient.exclusionsDuJour(jour: String): List<ExclusionCours> =
    get("/discipline/exclusions?jour=${ApiClient.q(jour)}", ListSerializer(ExclusionCours.serializer()))

suspend fun ApiClient.confirmerArriveeExclusion(punitionId: String, cle: String? = null) {
    postSansReponse("/discipline/exclusions/${ApiClient.seg(punitionId)}/arrivee", "{}", cle)
}
