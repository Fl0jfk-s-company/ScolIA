package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Inclusion : la personne de confiance (socle 35, IN9, INC-304) ----------
// Source : `ent-db/src/inclusion_delegation.rs`. Un titulaire ouvre une lecture seule à un proche déjà rattaché à
// l'enfant ; le serveur juge (autorité, rattachement, réglage de l'établissement). Rien n'est gardé hors ligne.

@Serializable
data class ProcheConfiance(@SerialName("user_id") val userId: String, val nom: String)

@Serializable
data class AccesConfiance(
    val id: String,
    val nom: String,
    /** Dernier jour d'accès, `AAAA-MM-JJ`. */
    val fin: String,
    @SerialName("nature_visible") val natureVisible: Boolean = false,
)

/** `GET /inclusion/delegations?eleve=` */
@Serializable
data class PersonnesConfiance(
    val active: Boolean = false,
    val candidats: List<ProcheConfiance> = emptyList(),
    val delegations: List<AccesConfiance> = emptyList(),
    @SerialName("fin_proposee") val finProposee: String,
)

@Serializable
data class DeleguerConfianceBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("user_id") val userId: String,
    val fin: String,
    @SerialName("nature_visible") val natureVisible: Boolean,
)

object Confiance {
    const val EXPLICATION =
        "Elle lit les convocations et les mesures de votre enfant jusqu'à la date choisie. Elle ne signe rien et vous pouvez retirer cet accès à tout moment."
    const val NATURE =
        "Lui montrer aussi le type exact des réunions (il peut révéler un accompagnement lié au handicap)"

    /** Rien à montrer : ni proche rattaché, ni accès déjà donné. */
    fun vide(p: PersonnesConfiance): Boolean = p.delegations.isEmpty() && (p.candidats.isEmpty() || !p.active)

    fun libelleAcces(a: AccesConfiance): String = "${a.nom} a accès jusqu'au ${Cdi.jour(a.fin)}"

    fun intentionOuvrir(eleveId: String, userId: String, fin: String, nature: Boolean): String = "confiance:$eleveId:$userId:$fin:$nature"

    fun intentionRetirer(id: String): String = "confiance-retrait:$id"
}

suspend fun ApiClient.personnesConfiance(eleveId: String): PersonnesConfiance =
    get("/inclusion/delegations?eleve=${ApiClient.q(eleveId)}", PersonnesConfiance.serializer())

suspend fun ApiClient.ouvrirConfiance(b: DeleguerConfianceBody, cle: String? = null) {
    postSansReponse("/inclusion/delegations", json.encodeToString(DeleguerConfianceBody.serializer(), b), cle)
}

suspend fun ApiClient.retirerConfiance(id: String, cle: String? = null) {
    postSansReponse("/inclusion/delegations/${ApiClient.seg(id)}/revoquer", cle = cle)
}
