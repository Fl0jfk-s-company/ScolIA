package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Demander un changement de classe ou d'enseignement (socle 5, STR-100, STR-108) ----------
// Source : `ent-types/src/structure_demandes.rs`. La famille ou l'élève majeur dépose, suit et retire ; l'avis et la
// décision restent au personnel, sur le web. Droits, majorité et règles de choix : le serveur juge.

@Serializable
data class OffreChangement(val id: String, val libelle: String)

@Serializable
data class ContexteChangement(val suivis: List<OffreChangement> = emptyList(), val offres: List<OffreChangement> = emptyList())

@Serializable
data class DemandeChangement(
    val id: String,
    /** `enseignement` ou `classe`. */
    val nature: String,
    @SerialName("offre_ajout") val offreAjout: String? = null,
    @SerialName("offre_retrait") val offreRetrait: String? = null,
    val motif: String = "",
    /** `deposee`, `acceptee`, `refusee`, `retiree`. */
    val etat: String,
    @SerialName("decision_motif") val decisionMotif: String? = null,
    val effet: String? = null,
)

@Serializable
data class DepotChangementBody(
    @SerialName("eleve_id") val eleveId: String,
    val nature: String,
    @SerialName("offre_ajout_id") val offreAjoutId: String? = null,
    @SerialName("offre_retrait_id") val offreRetraitId: String? = null,
    val motif: String,
)

object ChangementScolarite {
    val MODULE = Module("CHANGEMENT", "Changer de classe ou d'option", 79, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE }

    /** Comme sur le web : au plus deux demandes en attente à la fois. */
    const val MAX_EN_ATTENTE = 2

    fun peutDeposer(l: List<DemandeChangement>): Boolean = l.count { it.etat == "deposee" } < MAX_EN_ATTENTE

    fun libelleObjet(d: DemandeChangement): String {
        if (d.nature == "classe") return "Changement de classe"
        val r = d.offreRetrait
        val a = d.offreAjout
        return when {
            r != null && a != null -> "Arrêter $r et suivre $a"
            r != null -> "Arrêter $r"
            a != null -> "Suivre $a"
            else -> "Changement d'enseignement"
        }
    }

    fun libelleEtat(d: DemandeChangement): String = when (d.etat) {
        "acceptee" -> "Acceptée" + (d.effet?.let { ", à partir du ${Cdi.jour(it)}" } ?: "")
        "refusee" -> "Refusée" + (d.decisionMotif?.let { " : $it" } ?: "")
        "retiree" -> "Retirée"
        else -> "En attente"
    }

    /** Le motif est exigé ; un changement d'enseignement exige aussi d'arrêter ou de suivre quelque chose. */
    fun depot(eleveId: String, nature: String, ajout: String?, retrait: String?, motif: String): DepotChangementBody? {
        val m = motif.trim()
        if (m.isEmpty()) return null
        val classe = nature == "classe"
        if (!classe && ajout == null && retrait == null) return null
        return DepotChangementBody(eleveId, nature, ajout.takeUnless { classe }, retrait.takeUnless { classe }, m)
    }

    fun intentionDepot(b: DepotChangementBody): String = "changement:${b.eleveId}:${b.nature}:${b.offreAjoutId}:${b.offreRetraitId}:${b.motif}"

    fun intentionRetrait(id: String): String = "changement-retrait:$id"
}

suspend fun ApiClient.demandesChangement(eleveId: String): List<DemandeChangement> =
    get("/structure/demandes?eleve_id=${ApiClient.q(eleveId)}", ListSerializer(DemandeChangement.serializer()))

suspend fun ApiClient.contexteChangement(eleveId: String): ContexteChangement =
    get("/structure/demandes/contexte?eleve_id=${ApiClient.q(eleveId)}", ContexteChangement.serializer())

suspend fun ApiClient.deposerChangement(b: DepotChangementBody, cle: String? = null) {
    postSansReponse("/structure/demandes", json.encodeToString(DepotChangementBody.serializer(), b), cle)
}

suspend fun ApiClient.retirerChangement(id: String, cle: String? = null) {
    postSansReponse("/structure/demandes/${ApiClient.seg(id)}/retrait", cle = cle)
}
