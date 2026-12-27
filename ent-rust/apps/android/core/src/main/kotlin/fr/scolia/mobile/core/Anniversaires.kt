package fr.scolia.mobile.core

import kotlinx.serialization.Serializable

// ---------- Anniversaires du jour, sur l'accueil du personnel ----------
// Sources : `ent-types/src/anniversaires.rs` et `ent-api` (`/anniversaires`). Ni année ni âge ; le serveur filtre les
// élèves et les retraits. Aucune notification. La semaine et la saisie restent sur le web.

@Serializable
data class FeteEleve(val prenom: String, val nom: String, val classe: String = "")

@Serializable
data class FetePersonnel(val prenom: String, val nom: String, val fonction: String? = null)

@Serializable
data class FetesJour(
    val date: String,
    val eleves: List<FeteEleve> = emptyList(),
    val personnels: List<FetePersonnel> = emptyList(),
)

@Serializable
data class SemaineAnniversaires(val jours: List<FetesJour> = emptyList())

object Anniversaires {
    const val CHEMIN = "/anniversaires?jours=1"

    /** La ligne de l'accueil ; rien à fêter : pas de ligne. */
    fun ligne(a: SemaineAnniversaires): String? {
        val noms = a.jours.flatMap { j ->
            j.eleves.map { "${it.prenom} ${it.nom} (${it.classe})" } + j.personnels.map { "${it.prenom} ${it.nom}".trim() }
        }
        if (noms.isEmpty()) return null
        return "Anniversaires du jour : " + noms.joinToString(", ")
    }
}

// ---------- Appels ----------

suspend fun ApiClient.anniversairesDuJour(): SemaineAnniversaires = get(Anniversaires.CHEMIN, SemaineAnniversaires.serializer())

/** Un refus du serveur (compte sans annuaire) ne montre rien, sans message d'erreur. */
suspend fun ApiClient.ligneAnniversaires(): String = try {
    Anniversaires.ligne(anniversairesDuJour()).orEmpty()
} catch (e: ErreurApi.Interdit) {
    ""
}
