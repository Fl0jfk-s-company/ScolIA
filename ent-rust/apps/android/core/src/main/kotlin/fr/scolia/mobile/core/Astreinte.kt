package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// Astreinte technique (socle 44) : l'agent d'astreinte voit ses alertes et accuse réception. Le reste est sur le web.

@Serializable
data class AppelAstreinte(
    @SerialName("intervention_id") val interventionId: String,
    val lieu: String? = null,
    @SerialName("accuse_le") val accuseLe: String? = null,
    @SerialName("pour_moi") val pourMoi: Boolean = false,
)

suspend fun ApiClient.appelsAstreinte(): List<AppelAstreinte> =
    get("/materiel/astreintes/appels", ListSerializer(AppelAstreinte.serializer()))

suspend fun ApiClient.accuserAstreinte(intervention: String) {
    envoyerSansReponse("POST", "/materiel/interventions/${ApiClient.seg(intervention)}/accuser", "{}")
}

object Astreinte {
    val MODULE = Module("ASTREINTE", "Astreinte", 115, "materiel")

    val DECLARATION: DeclarationModule = declarer(MODULE) {
        it.profil == Profil.PERSONNEL && it.aEtablissement("agenda.lieux.lire")
    }
}
