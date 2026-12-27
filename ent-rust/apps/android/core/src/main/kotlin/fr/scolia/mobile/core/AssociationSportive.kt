package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Association sportive (socle 43, lot PS4) ----------
// Source : `ent-types/src/association_sportive.rs`. L'appli lit les convocations de l'enfant ou de l'élève et y répond.
// L'adhésion, la composition des équipes, les présences et les résultats se gèrent sur le web (D-003).

@Serializable
data class MaConvocationSportive(
    val id: String,
    val libelle: String,
    @SerialName("equipe_libelle") val equipeLibelle: String = "",
    val lieu: String,
    val jour: String,
    /** `HH:MM:SS`. */
    @SerialName("heure_rdv") val heureRdv: String,
    /** `prevue`, `annulee`, `terminee`. */
    val etat: String,
    /** `confirme`, `indisponible` ou absent. */
    val reponse: String? = null,
    val resultat: String? = null,
    val performance: String? = null,
    val repondable: Boolean = false,
)

@Serializable
data class MonEleveSportif(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_libelle") val eleveLibelle: String = "",
    val convocations: List<MaConvocationSportive> = emptyList(),
)

@Serializable
data class MonAssociationSportive(val eleves: List<MonEleveSportif> = emptyList())

@Serializable
data class ReponseConvocationBody(val reponse: String)

suspend fun ApiClient.monAssociationSportive(): MonAssociationSportive =
    get("/association-sportive/mes", MonAssociationSportive.serializer())

suspend fun ApiClient.repondreConvocationSportive(id: String, reponse: String, cle: String? = null) {
    postSansReponse(
        "/association-sportive/mes/convocations/${ApiClient.seg(id)}/reponse",
        json.encodeToString(ReponseConvocationBody.serializer(), ReponseConvocationBody(reponse)),
        cle = cle,
    )
}

object AssociationSportive {
    /** Côté famille et élève : les convocations de l'association sportive. */
    val MODULE = Module("ASSOCIATION_SPORTIVE", "Association sportive", 145, "calendrier")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE || c.profil == Profil.ELEVE }

    fun libelleReponse(c: MaConvocationSportive): String = when {
        c.etat == "annulee" -> "Annulée"
        c.reponse == "confirme" -> "Présence confirmée"
        c.reponse == "indisponible" -> "Indisponible"
        else -> "Sans réponse"
    }

    /** « Gymnase · rendez-vous à 13:00 ». */
    fun rendezVous(c: MaConvocationSportive): String = "${c.lieu} · rendez-vous à ${c.heureRdv.take(5)}"
}
