package fr.scolia.mobile.core

import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// Restauration (socle 40, R6 et R7) pour les familles et l'élève majeur : choix alimentaires non médicaux et demandes de
// remise. Le serveur décide de tout (qui déclare, quels codes, quelles dates). Une allergie ne se déclare jamais ici.

@Serializable
data class PreferencesRepas(val actives: Boolean = false, val codes: List<String> = emptyList())

@Serializable
data class PreferencesRepasBody(val codes: List<String>)

@Serializable
data class RemiseRepas(val id: String, val du: String, val au: String, val motif: String = "", val statut: String = "")

@Serializable
data class DemandeRemiseBody(val du: String, val au: String, val motif: String)

object RestaurationPlus {
    val PREFERENCES = listOf("vegetarien", "sans_viande", "sans_porc", "sans_poisson")

    val MOTIFS_REMISE = listOf("absence_justifiee", "stage", "depart", "autre")

    fun libelle(c: String): String = when (c) {
        "vegetarien" -> "Végétarien"
        "sans_viande" -> "Sans viande"
        "sans_porc" -> "Sans porc"
        "sans_poisson" -> "Sans poisson"
        "absence_justifiee" -> "Absence justifiée"
        "stage" -> "Stage"
        "depart" -> "Départ"
        "autre" -> "Autre"
        "deposee" -> "À décider"
        "accordee" -> "Accordée"
        "refusee" -> "Refusée"
        else -> c
    }

    /** Ajoute ou retire un choix, dans l'ordre du catalogue ; un code inconnu est écarté. */
    fun basculer(codes: List<String>, code: String): List<String> {
        val choisis = if (code in codes) codes - code else codes + code
        return PREFERENCES.filter { it in choisis }
    }
}

suspend fun ApiClient.preferencesRepas(eleveId: String): PreferencesRepas =
    get("/eleves/${ApiClient.seg(eleveId)}/repas/preferences", PreferencesRepas.serializer())

suspend fun ApiClient.poserPreferencesRepas(eleveId: String, codes: List<String>, cle: String? = null) =
    envoyerSansReponse("PUT", "/eleves/${ApiClient.seg(eleveId)}/repas/preferences", json.encodeToString(PreferencesRepasBody.serializer(), PreferencesRepasBody(codes)), cle = cle)

suspend fun ApiClient.remisesRepas(eleveId: String): List<RemiseRepas> =
    get("/eleves/${ApiClient.seg(eleveId)}/repas/remises", ListSerializer(RemiseRepas.serializer()))

suspend fun ApiClient.demanderRemiseRepas(eleveId: String, corps: DemandeRemiseBody, cle: String? = null) =
    envoyerSansReponse("POST", "/eleves/${ApiClient.seg(eleveId)}/repas/remises", json.encodeToString(DemandeRemiseBody.serializer(), corps), cle = cle)
