package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Les délégués et leur classe (instances, DEM) ----------
// Source : `ent-db/src/campagne_espace.rs` ; routes `/espaces-delegues`. L'élève écrit à sa classe ; le professeur principal
// ou l'organisateur des élections valide ou écarte. Le serveur décide des classes, de la modération et de ce qui est visible.

@Serializable
data class MessageClasse(
    val id: String,
    val auteur: String,
    val texte: String,
    @SerialName("cree_le") val creeLe: String,
    @SerialName("en_attente") val enAttente: Boolean = false,
)

@Serializable
data class EspaceClasse(
    @SerialName("classe_id") val classeId: String,
    val classe: String,
    @SerialName("peut_moderer") val peutModerer: Boolean = false,
    val messages: List<MessageClasse> = emptyList(),
)

@Serializable
data class MessageClasseBody(val texte: String)

@Serializable
data class DecisionMessageClasseBody(val valider: Boolean)

object EspaceDelegues {
    val MODULE = Module("ESPACE_DELEGUES", "Délégués et classe", 78, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.ELEVE || (c.profil == Profil.PERSONNEL && (c.enseigne || c.aEtablissement("elections.organiser")))
    }

    const val LONGUEUR_MAX = 1000

    /** Le message prêt à envoyer, ou `null` s'il est vide ou trop long. */
    fun message(texte: String): String? = texte.trim().takeIf { it.isNotEmpty() && it.length <= LONGUEUR_MAX }

    fun intentionEnvoi(classeId: String, texte: String): String = "espace-delegues:$classeId:$texte"

    fun intentionDecision(id: String, valider: Boolean): String = "espace-delegues-decision:$id:$valider"
}

suspend fun ApiClient.espacesDelegues(): List<EspaceClasse> = get("/espaces-delegues", ListSerializer(EspaceClasse.serializer()))

suspend fun ApiClient.ecrireClasse(classeId: String, texte: String, cle: String? = null) {
    postSansReponse("/espaces-delegues/${ApiClient.seg(classeId)}", json.encodeToString(MessageClasseBody.serializer(), MessageClasseBody(texte)), cle)
}

suspend fun ApiClient.deciderMessageClasse(id: String, valider: Boolean, cle: String? = null) {
    postSansReponse("/espaces-delegues/messages/${ApiClient.seg(id)}", json.encodeToString(DecisionMessageClasseBody.serializer(), DecisionMessageClasseBody(valider)), cle)
}
