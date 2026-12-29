package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Appel du premier degré vu par la famille (socle 50, E50-1) ----------
// Sources : `ent-types/src/ecole.rs` (`AppelFamilleDto`) ; `GET /ecoles/famille/appels/{eleve}` et
// `POST /vs/declarations/famille`. Le serveur juge le lien et le droit de justifier. Rien en cache.

@Serializable
data class AppelEcoleMobile(
    val jour: String,
    @SerialName("demi_journee") val demiJournee: String,
    val statut: String,
    @SerialName("heure_arrivee") val heureArrivee: String? = null,
)

@Serializable
data class DeclarationFamilleBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("debut_jour") val debutJour: String,
    @SerialName("debut_heure") val debutHeure: String? = null,
    @SerialName("fin_jour") val finJour: String,
    @SerialName("fin_heure") val finHeure: String? = null,
    val motif: String,
)

/** Logique d'écran pure. */
object EcoleFamille {
    /** `matin`, `apres_midi` ou `journee`. */
    val MOMENTS = listOf("journee" to "Toute la journée", "matin" to "Le matin", "apres_midi" to "L'après-midi")

    fun libelle(a: AppelEcoleMobile): String {
        val demi = if (a.demiJournee == "matin") "matin" else "après-midi"
        return "${a.jour.substring(8, 10)}/${a.jour.substring(5, 7)} $demi"
    }

    fun presence(a: AppelEcoleMobile): String = when (a.statut) {
        "absent" -> "Absent"
        "retard" -> a.heureArrivee?.let { "Retard, arrivé à ${it.take(5)}" } ?: "Retard"
        else -> "Présent"
    }

    private val JOUR = Regex("""\d{4}-\d{2}-\d{2}""")

    fun corps(eleveId: String, jour: String, moment: String, motif: String): DeclarationFamilleBody? {
        val j = jour.trim()
        if (!JOUR.matches(j) || motif.isBlank()) return null
        val (debut, fin) = when (moment) {
            "matin" -> "08:30:00" to "12:00:00"
            "apres_midi" -> "13:30:00" to "17:00:00"
            else -> null to null
        }
        return DeclarationFamilleBody(eleveId, j, debut, j, fin, motif)
    }

    fun intention(b: DeclarationFamilleBody): String = "absence-famille:${b.eleveId}:${b.debutJour}:${b.debutHeure}:${b.motif}"
}

suspend fun ApiClient.appelsFamilleEcole(eleveId: String, du: String, au: String): List<AppelEcoleMobile> =
    get("/ecoles/famille/appels/${ApiClient.seg(eleveId)}?du=$du&au=$au", ListSerializer(AppelEcoleMobile.serializer()))

suspend fun ApiClient.declarerAbsenceFamille(corps: DeclarationFamilleBody, cle: String? = null): DeclarationEnregistree =
    post("/vs/declarations/famille", json.encodeToString(DeclarationFamilleBody.serializer(), corps), DeclarationEnregistree.serializer(), cle = cle)
