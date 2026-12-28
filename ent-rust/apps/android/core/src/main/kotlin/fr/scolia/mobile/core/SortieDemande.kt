package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Sortie exceptionnelle (socle 14, AS3) : la famille demande, la vie scolaire décide (web) ----------
// Routes `GET|POST /eleves/{id}/sorties/demandes`. Le serveur juge tout (droit du lien, jour passé, interdiction).

@Serializable
data class DemandeSortie(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val jour: String,
    val creneau: String,
    val motif: String,
    val statut: String,
    @SerialName("decision_note") val decisionNote: String = "",
)

@Serializable
data class DemandeSortieBody(val jour: String, val creneau: String, val motif: String)

object SortieDemande {
    val MODULE = Module("SORTIE_DEMANDE", "Sortie exceptionnelle", 116, "personne")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    val CRENEAUX = listOf("matin", "midi", "soir")

    fun libelleCreneau(c: String) = when (c) {
        "matin" -> "Matin"
        "midi" -> "Midi"
        else -> "Soir"
    }

    fun libelleStatut(s: String) = when (s) {
        "acceptee" -> "Acceptée"
        "refusee" -> "Refusée"
        else -> "En attente de réponse"
    }

    /** Jour au format AAAA-MM-JJ et motif de 1 à 500 caractères ; sinon `null`. */
    fun corps(jour: String, creneau: String, motif: String): DemandeSortieBody? {
        val j = jour.trim()
        val m = motif.trim()
        return if (!Regex("\\d{4}-\\d{2}-\\d{2}").matches(j) || creneau !in CRENEAUX || m.isEmpty() || m.length > 500) null
        else DemandeSortieBody(j, creneau, m)
    }

    fun intention(eleveId: String, b: DemandeSortieBody) = "sortie:$eleveId:${b.jour}:${b.creneau}:${b.motif}"
}

suspend fun ApiClient.demandesSortie(eleveId: String): List<DemandeSortie> =
    get("/eleves/${ApiClient.seg(eleveId)}/sorties/demandes", ListSerializer(DemandeSortie.serializer()))

suspend fun ApiClient.demanderSortie(eleveId: String, corps: DemandeSortieBody, cle: String? = null): DemandeSortie =
    post("/eleves/${ApiClient.seg(eleveId)}/sorties/demandes", json.encodeToString(DemandeSortieBody.serializer(), corps), DemandeSortie.serializer(), cle = cle)
