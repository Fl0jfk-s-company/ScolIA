package fr.scolia.mobile.core

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject

// « Urgence en classe » (socle 34, SAN-308) depuis l'appel : l'infirmerie et la vie scolaire sont prévenues, les numéros
// d'urgence s'affichent. Jamais mis en attente hors ligne : sans réseau, on appelle soi-même.

@Serializable
data class UrgenceEnvoyee(val prevenus: Int = 0, val numeros: List<List<String>> = emptyList())

object UrgenceClasse {
    const val SECOURS = "En cas de danger, appelez d'abord le 15 ou le 112."

    fun compteRendu(u: UrgenceEnvoyee): String {
        val numeros = u.numeros.filter { it.size == 2 }.joinToString(" · ") { "${it[0]} : ${it[1]}" }
        val tete = if (u.prevenus == 0) "Personne n'a pu être prévenu : appelez vous-même." else "${u.prevenus} personne(s) prévenue(s)."
        return "$tete $numeros".trim()
    }
}

suspend fun ApiClient.urgenceClasse(lieu: String, eleveId: String?): UrgenceEnvoyee {
    val corps = buildJsonObject {
        put("lieu", JsonPrimitive(lieu))
        put("eleve_id", eleveId?.let(::JsonPrimitive) ?: JsonNull)
    }
    return post("/sante/urgence-classe", corps.toString(), UrgenceEnvoyee.serializer())
}
