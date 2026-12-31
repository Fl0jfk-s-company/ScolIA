package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Accueil : la liste du jour (socle 19, lots AG8 et AG9) ----------
// Sources : `ent-types/src/agenda.rs`, `ent-db/src/agenda_accueil.rs`. Jamais de motif ; droit `accueil.visiteurs`.
// Jamais en cache hors ligne : ce sont des noms de familles.

@Serializable
data class Attendu(
    @SerialName("heure_debut") val heureDebut: String? = null,
    @SerialName("heure_fin") val heureFin: String? = null,
    val libelle: String,
    val lieu: String? = null,
    @SerialName("hote_nom") val hote: String? = null,
    val attendus: List<String> = emptyList(),
    val annule: Boolean = false,
    @SerialName("rdv_id") val rdvId: String? = null,
    val arrivee: String? = null,
)

@Serializable
data class JourAccueil(val jour: String, val elements: List<Attendu> = emptyList())

object AccueilMobile {
    const val DROIT = "accueil.visiteurs"

    /** Qui est attendu, ou à défaut l'intitulé. */
    fun titre(a: Attendu): String = a.attendus.joinToString(", ").ifEmpty { a.libelle }

    fun detail(a: Attendu): String {
        val heure = a.heureDebut?.take(5) ?: "Journée"
        return listOfNotNull(heure, a.libelle.takeIf { a.attendus.isNotEmpty() }, a.hote?.let { "pour $it" }, a.lieu)
            .joinToString(" · ")
    }

    fun etat(a: Attendu): String? = when {
        a.annule -> "Annulé"
        a.arrivee != null -> "Arrivé à ${a.arrivee.take(5)}"
        else -> null
    }

    fun peutNoter(a: Attendu): Boolean = a.rdvId != null && a.arrivee == null && !a.annule
}

suspend fun ApiClient.accueilJour(): JourAccueil = get("/agenda/accueil", JourAccueil.serializer())

suspend fun ApiClient.noterArrivee(rdvId: String) {
    envoyerSansReponse("POST", "/agenda/accueil/${ApiClient.seg(rdvId)}/arrivee", null)
}
