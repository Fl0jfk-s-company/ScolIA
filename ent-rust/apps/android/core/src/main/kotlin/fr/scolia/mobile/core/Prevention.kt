package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Prévention des violences et du harcèlement (migration 7010) ----------
// Sources : `ent-types/src/prevention.rs`, `ent-api/src/prevention.rs`. Familles : annonce de la passation et opposition ;
// personnes désignées : leurs séances, les élèves à ne pas solliciter, les nombres de copies. **Aucune réponse d'élève**
// n'est saisie ni affichée (le questionnaire est sur papier) ; la conduite de la campagne reste sur le web (D-003).

@Serializable
data class CampagneFamille(
    @SerialName("campagne_id") val campagneId: String,
    val nature: String = "",
    @SerialName("eleve_id") val eleveId: String,
    val prenom: String = "",
    @SerialName("passation_debut") val debut: String = "",
    @SerialName("passation_fin") val fin: String = "",
    val opposee: Boolean = false,
    @SerialName("peut_ecrire") val peutEcrire: Boolean = false,
    val texte: String = "",
)

@Serializable
data class CampagnePrevention(
    val id: String,
    val nature: String = "",
    val annee: Int = 0,
    @SerialName("passation_debut") val debut: String = "",
    @SerialName("passation_fin") val fin: String = "",
    val close: Boolean = false,
)

@Serializable
data class SeancePrevention(
    val id: String,
    val classe: String = "",
    @SerialName("prevue_le") val prevueLe: String = "",
    val enseignant: String? = null,
    val formee: String? = null,
    val etat: String = "",
    val recueillis: Int? = null,
    val nominatifs: Int? = null,
    val preoccupants: Int? = null,
    val opposes: List<String> = emptyList(),
)

@Serializable
data class CampagnePreventionDetail(
    val campagne: CampagnePrevention,
    val seances: List<SeancePrevention> = emptyList(),
)

@Serializable
data class OppositionPreventionBody(@SerialName("eleve_id") val eleveId: String)

@Serializable
data class EtatSeancePreventionBody(
    val etat: String,
    val recueillis: Int? = null,
    val nominatifs: Int? = null,
    val preoccupants: Int? = null,
)

val MODULE_MA_PREVENTION = Module("MA_PREVENTION", "Prévention", 113, "valide")
val MODULE_PASSATIONS_PREVENTION = Module("PASSATIONS_PREVENTION", "Passations de prévention", 114, "valide")

val declarationMaPrevention = declarer(MODULE_MA_PREVENTION) { it.profil == Profil.FAMILLE }

/**
 * Personnel susceptible d'être désigné (enseignants, vie scolaire, infirmerie, direction). Une désignation n'est pas un
 * droit : le serveur liste ce qui concerne la personne.
 */
val declarationPassationsPrevention = declarer(MODULE_PASSATIONS_PREVENTION) { c ->
    c.profil == Profil.PERSONNEL && listOf("cahier.ecrire", "appel.verifier", "sante.registre.saisir", "prevention.gerer").any { c.a(it) }
}

/** Logique d'écran pure (testée hors Android). Le serveur reste la référence pour toute règle. */
object Prevention {
    fun libelleNature(n: String) = when (n) {
        "vss" -> "Questionnaire sur les violences"
        "harcelement" -> "Grille sur le harcèlement"
        else -> "Campagne de prévention"
    }

    fun periode(debut: String, fin: String) = "Du ${Recus.date(debut)} au ${Recus.date(fin)}"

    fun libelleEtat(e: String) = when (e) {
        "prevue" -> "Prévue"
        "faite" -> "Faite"
        "reportee" -> "Reportée"
        "annulee" -> "Annulée"
        else -> e
    }

    fun aNoter(c: CampagnePrevention, s: SeancePrevention) = !c.close && (s.etat == "prevue" || s.etat == "reportee")

    /** Corps d'une séance faite, ou `null` si les nombres saisis ne tiennent pas (le serveur revérifie). */
    fun faite(recueillis: String, nominatifs: String, preoccupants: String): EtatSeancePreventionBody? {
        val r = recueillis.trim().toIntOrNull() ?: return null
        val n = nominatifs.trim().toIntOrNull() ?: return null
        val p = preoccupants.trim().toIntOrNull() ?: return null
        if (r !in 0..100 || n !in 0..r || p !in 0..r) return null
        return EtatSeancePreventionBody("faite", r, n, p)
    }

    fun comptes(s: SeancePrevention) = s.recueillis?.let {
        "Recueillis : $it. Nominatifs : ${s.nominatifs ?: 0}. Préoccupants : ${s.preoccupants ?: 0}."
    }
}

// ---------- Appels ----------

suspend fun ApiClient.preventionFamille(): List<CampagneFamille> =
    get("/prevention/famille", ListSerializer(CampagneFamille.serializer()))

suspend fun ApiClient.preventionOpposer(campagne: String, eleve: String, opposer: Boolean, cle: String? = null) {
    val geste = if (opposer) "opposition" else "retrait"
    postSansReponse(
        "/prevention/famille/campagnes/$campagne/$geste",
        json.encodeToString(OppositionPreventionBody.serializer(), OppositionPreventionBody(eleve)),
        cle,
    )
}

suspend fun ApiClient.preventionCampagnes(): List<CampagnePrevention> =
    get("/prevention/campagnes", ListSerializer(CampagnePrevention.serializer()))

suspend fun ApiClient.preventionCampagne(id: String): CampagnePreventionDetail =
    get("/prevention/campagnes/$id", CampagnePreventionDetail.serializer())

suspend fun ApiClient.preventionNoterSeance(seance: String, corps: EtatSeancePreventionBody, cle: String? = null) {
    postSansReponse("/prevention/seances/$seance/etat", json.encodeToString(EtatSeancePreventionBody.serializer(), corps), cle)
}
