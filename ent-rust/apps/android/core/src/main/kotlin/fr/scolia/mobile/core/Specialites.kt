package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Découverte des spécialités : l'élève ou son responsable choisit ses créneaux puis valide ----------
// Source : `ent-api/src/specialites.rs`. Le serveur juge les places, les doublons, les chevauchements, la date limite et le
// lien de la famille ; il ne transmet à chacun que ses enfants. La préparation de la campagne reste sur le web (D-003).

@Serializable
data class CreneauSpecialite(
    val id: String,
    val specialite: String,
    val animateur: String = "",
    val salle: String = "",
    val jour: String,
    val debut: String,
    val fin: String,
    val places: Int,
    val pris: Int,
)

@Serializable
data class EleveSpecialites(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val classe: String,
    val choisis: List<String> = emptyList(),
    val valide: Boolean = false,
)

@Serializable
data class CampagneSpecialites(
    val id: String,
    val titre: String,
    val description: String = "",
    @SerialName("min_choix") val minChoix: Int,
    @SerialName("max_choix") val maxChoix: Int,
    val limite: String? = null,
    val ouverte: Boolean = false,
    val creneaux: List<CreneauSpecialite> = emptyList(),
    val eleves: List<EleveSpecialites> = emptyList(),
)

@Serializable
data class EcranSpecialites(val campagnes: List<CampagneSpecialites> = emptyList())

@Serializable
data class ChoixSpecialiteBody(@SerialName("eleve_id") val eleveId: String, @SerialName("creneau_id") val creneauId: String)

@Serializable
data class ValidationSpecialitesBody(@SerialName("eleve_id") val eleveId: String, val valider: Boolean)

object Specialites {
    val MODULE = Module("SPECIALITES", "Spécialités", 168, "liste")

    /** Élève et famille seulement ; le serveur reste seul juge de chaque appel. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE }

    /** « Mathématiques, 25/01 de 09:00 à 10:00, B12, Mme Martin ». */
    fun libelle(c: CreneauSpecialite): String {
        val jour = c.jour.split("-").let { if (it.size == 3) "${it[2]}/${it[1]}" else c.jour }
        return listOf(c.specialite, "$jour de ${c.debut} à ${c.fin}", c.salle, c.animateur).filter { it.isNotBlank() }.joinToString(", ")
    }

    fun places(c: CreneauSpecialite): String = (c.places - c.pris).let { if (it <= 0) "complet" else "$it place(s)" }

    /** La validation n'est proposée qu'une fois le minimum atteint. */
    fun validable(c: CampagneSpecialites, e: EleveSpecialites) = c.ouverte && !e.valide && e.choisis.size >= c.minChoix

    /** Créneaux encore proposables à l'élève (le serveur juge doublons et chevauchements). */
    fun proposables(c: CampagneSpecialites, e: EleveSpecialites): List<CreneauSpecialite> =
        if (!c.ouverte || e.valide || e.choisis.size >= c.maxChoix) emptyList()
        else c.creneaux.filter { it.id !in e.choisis && it.pris < it.places }
}

// ---------- Appels ----------

suspend fun ApiClient.specialites(): EcranSpecialites = get("/specialites", EcranSpecialites.serializer())

suspend fun ApiClient.choisirSpecialite(eleve: String, creneau: String, cle: String? = null) {
    envoyerSansReponse("POST", "/specialites/choix", json.encodeToString(ChoixSpecialiteBody.serializer(), ChoixSpecialiteBody(eleve, creneau)), cle)
}

suspend fun ApiClient.retirerSpecialite(eleve: String, creneau: String, cle: String? = null) {
    envoyerSansReponse("POST", "/specialites/choix/retrait", json.encodeToString(ChoixSpecialiteBody.serializer(), ChoixSpecialiteBody(eleve, creneau)), cle)
}

suspend fun ApiClient.validerSpecialites(campagne: String, eleve: String, valider: Boolean, cle: String? = null) {
    envoyerSansReponse(
        "POST", "/specialites/campagnes/${ApiClient.seg(campagne)}/validation",
        json.encodeToString(ValidationSpecialitesBody.serializer(), ValidationSpecialitesBody(eleve, valider)), cle,
    )
}
